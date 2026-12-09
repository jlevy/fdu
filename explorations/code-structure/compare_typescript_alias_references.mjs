// Whole-source proof of written TypeReference syntax within named type aliases.
import assert from "node:assert/strict";
import { isUtf8 } from "node:buffer";
import { createHash } from "node:crypto";
import { readFileSync, readdirSync } from "node:fs";
import { extname, join, posix, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { isDeepStrictEqual } from "node:util";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";

const extensions = new Set([".ts", ".tsx", ".mts", ".cts"]);
const excludedCarriers = () => ({ typeQuery: 0, importType: 0, typeofImportType: 0 });
const refused = (diagnostics) => ({ status: "native_rejected", diagnostics, aliases: 0, references: [], excluded: {} });
const reject = (message) => refused([{ message }]);

function readSource(filename, raw) {
  if (!extensions.has(extname(filename))) return reject("Alias references require TypeScript");
  if (!isUtf8(raw)) return reject("Source is not valid UTF-8");
  return raw.toString("utf8");
}

// Both frontends report UTF-16 coordinates. The shared code only converts the
// coordinates and spells the ranges from the exact source that was parsed.
function materialize(source, occurrences) {
  const positions = new Set();
  for (const { range, owner, name, parts, envelope, items } of occurrences) {
    positions.add(owner);
    for (const span of [range, name, ...parts, ...(envelope ? [envelope, ...items] : [])]) {
      positions.add(span.start);
      positions.add(span.end);
    }
  }
  const bytes = new Map();
  let previous = 0;
  let offset = 0;
  for (const position of [...positions].sort((left, right) => left - right)) {
    offset += Buffer.byteLength(source.slice(previous, position));
    bytes.set(position, offset);
    previous = position;
  }
  const spelling = ({ start, end }) => ({ start: bytes.get(start), end: bytes.get(end), text: source.slice(start, end) });
  return occurrences.map(({ range, owner, name, parts, envelope, items }) => ({
    start: bytes.get(range.start), end: bytes.get(range.end), owner: bytes.get(owner),
    name: { ...spelling(name), parts: parts.map(spelling) },
    arguments: envelope ? { ...spelling(envelope), items: items.map(spelling) } : null,
  })).sort((left, right) => left.start - right.start || left.end - right.end || left.owner - right.owner);
}

function typescriptNameParts(ts, name) {
  const parts = [];
  while (ts.isQualifiedName(name)) {
    parts.push(name.right);
    name = name.left;
  }
  parts.push(name);
  return parts.reverse();
}

/** Project written alias references using TypeScript's own AST and generic delimiters. */
export function projectTypeScriptAliasReferences(ts, filename, raw) {
  const source = readSource(filename, raw);
  if (typeof source !== "string") return source;
  const tree = ts.createSourceFile(filename, source, ts.ScriptTarget.Latest, false);
  if (tree.parseDiagnostics.length) {
    return refused(tree.parseDiagnostics.map(({ code, messageText }) => ({ code, message: ts.flattenDiagnosticMessageText(messageText, "\n") })));
  }

  const excluded = excludedCarriers();
  const range = (node) => ({ start: node.getStart(tree), end: node.end });
  const pending = [{ node: tree, owner: null }];
  const occurrences = [];
  let aliases = 0;
  while (pending.length) {
    const { node, owner } = pending.pop();
    const alias = ts.isTypeAliasDeclaration(node);
    if (alias) aliases++;
    if (owner !== null) {
      const typeReference = ts.isTypeReferenceNode(node);
      const typeQuery = ts.isTypeQueryNode(node);
      const importType = ts.isImportTypeNode(node);
      const args = node.typeArguments;
      if ((typeReference || typeQuery || importType) && args && (!args.length || (!importType && args.hasTrailingComma))) {
        return reject("Malformed type argument list in alias RHS");
      }
      if (typeQuery) excluded.typeQuery++;
      if (importType) {
        if (!ts.isLiteralTypeNode(node.argument) || !ts.isStringLiteral(node.argument.literal)) {
          return reject("Import type requires a string literal in alias RHS");
        }
        excluded[node.isTypeOf ? "typeofImportType" : "importType"]++;
      }
      if (typeReference) {
        const name = node.typeName;
        const opening = args && node.getChildren(tree).find((child) => child.kind === ts.SyntaxKind.LessThanToken);
        const closing = args && node.getLastToken(tree);
        if (args && (!opening || closing?.kind !== ts.SyntaxKind.GreaterThanToken)) {
          return reject("Type reference lacks written argument delimiters");
        }
        occurrences.push({
          range: range(node), owner, name: range(name), parts: typescriptNameParts(ts, name).map(range),
          envelope: args ? { start: opening.getStart(tree), end: closing.end } : null, items: (args ?? []).map(range),
        });
      }
    }
    const aliasAnchor = alias ? node.name.getStart(tree) : null;
    ts.forEachChild(node, (child) => {
      const childOwner = alias && child === node.type ? aliasAnchor : alias ? null : owner;
      pending.push({ node: child, owner: childOwner });
    });
  }
  return { status: "accepted", diagnostics: [], aliases, references: materialize(source, occurrences), excluded };
}

function oxcNameParts(name) {
  const parts = [];
  while (name.type === "TSQualifiedName") {
    parts.push(name.right);
    name = name.left;
  }
  parts.push(name);
  return parts.reverse();
}

function oxcHasTrailingComma(source, comments, args) {
  // The ESTree envelope keeps delimiters and comments but has no comma nodes.
  const start = args.params.at(-1).end;
  const tail = source.slice(start, args.end);
  for (let comma = tail.indexOf(","); comma >= 0; comma = tail.indexOf(",", comma + 1)) {
    const at = start + comma;
    if (!comments.some(({ start, end }) => start <= at && at < end)) return true;
  }
  return false;
}

/** Project the same written feature independently from Oxc's ESTree. */
export function projectOxcAliasReferences(oxc, filename, raw) {
  const source = readSource(filename, raw);
  if (typeof source !== "string") return source;
  const parsed = oxc.parseSync(filename, source, { astType: "ts" });
  if (parsed.errors.length) return refused(parsed.errors);

  const excluded = excludedCarriers();
  const range = ({ start, end }) => ({ start, end });
  const pending = [{ node: parsed.program, parent: null, owner: null }];
  const occurrences = [];
  let aliases = 0;
  while (pending.length) {
    const { node, parent, owner } = pending.pop();
    const alias = node.type === "TSTypeAliasDeclaration";
    if (alias) aliases++;
    if (owner !== null) {
      const typeReference = node.type === "TSTypeReference";
      const typeQuery = node.type === "TSTypeQuery";
      const importType = node.type === "TSImportType";
      const args = node.typeArguments;
      if ((typeReference || typeQuery || importType) && args && (!args.params.length ||
        (!importType && oxcHasTrailingComma(source, parsed.comments, args)))) {
        return reject("Malformed type argument list in alias RHS");
      }
      if (typeQuery && node.exprName.type !== "TSImportType") excluded.typeQuery++;
      if (importType) {
        if (node.argument.type !== "TSLiteralType" || node.argument.literal.type !== "Literal" || typeof node.argument.literal.value !== "string") {
          return reject("Import type requires a string literal in alias RHS");
        }
        const typeofImport = parent.type === "TSTypeQuery" && parent.exprName === node;
        excluded[typeofImport ? "typeofImportType" : "importType"]++;
      }
      if (typeReference) {
        const name = node.typeName;
        occurrences.push({
          range: range(node), owner, name: range(name), parts: oxcNameParts(name).map(range),
          envelope: args ? range(args) : null, items: (args?.params ?? []).map(range),
        });
      }
    }
    for (const [key, value] of Object.entries(node)) {
      const childOwner = alias && key === "typeAnnotation" ? node.id.start : alias ? null : owner;
      if (Array.isArray(value)) {
        for (const child of value) {
          if (typeof child?.type === "string") pending.push({ node: child, parent: node, owner: childOwner });
        }
      } else if (typeof value?.type === "string") {
        pending.push({ node: value, parent: node, owner: childOwner });
      }
    }
  }
  return { status: "accepted", diagnostics: [], aliases, references: materialize(source, occurrences), excluded };
}

export function sourceFiles(root) {
  const files = [];
  const pending = [""];
  while (pending.length) {
    const parent = pending.pop();
    for (const entry of readdirSync(join(root, parent), { withFileTypes: true })) {
      const path = posix.join(parent, entry.name);
      if (entry.isDirectory()) pending.push(path);
      else if (entry.isFile() && extensions.has(extname(entry.name))) files.push(path);
    }
  }
  return files.sort();
}

function compareCorpus(ts, oxc, root, pin) {
  const paths = sourceFiles(root);
  assert.ok(paths.length, "No TypeScript originals in the supplied root");
  const digest = createHash("sha256");
  const summary = {
    files: paths.length, bytes: 0, exactFiles: 0, filesWithReferences: 0, disagreements: 0,
    aliases: 0, references: 0, qualified: 0, withArguments: 0, argumentItems: 0,
    byExtension: Object.create(null), excluded: excludedCarriers(),
  };
  const files = [];
  for (const source of paths) {
    const raw = readFileSync(join(root, source));
    const sha256 = createHash("sha256").update(raw).digest("hex");
    digest.update(`${JSON.stringify(source)}\t${sha256}\n`);
    summary.bytes += raw.length;
    const reference = projectTypeScriptAliasReferences(ts, source, raw);
    const candidate = projectOxcAliasReferences(oxc, source, raw);
    const file = { source, bytes: raw.length, sha256 };
    files.push(file);
    if (reference.status !== "accepted" || !isDeepStrictEqual(reference, candidate)) {
      summary.disagreements++;
      file.disagreement = { reference, candidate };
      continue;
    }
    const { aliases, references, excluded } = candidate;
    Object.assign(file, { aliases, references, excluded });
    summary.exactFiles++;
    if (references.length) summary.filesWithReferences++;
    summary.aliases += aliases;
    summary.references += references.length;
    summary.qualified += references.filter(({ name }) => name.parts.length > 1).length;
    summary.withArguments += references.filter((reference) => reference.arguments).length;
    summary.argumentItems += references.reduce((count, reference) => count + (reference.arguments?.items.length ?? 0), 0);
    const extension = extname(source);
    summary.byExtension[extension] = (summary.byExtension[extension] ?? 0) + references.length;
    for (const [carrier, count] of Object.entries(excluded)) summary.excluded[carrier] += count;
  }
  const sourceManifestSha256 = digest.digest("hex");
  assert.equal(sourceManifestSha256, pin, "Source inventory differs from its registered digest");
  return {
    schema: 1, sourceManifestSha256,
    oracle: { name: "typescript", version: ts.version },
    candidate: { name: "oxc-parser", version: "0.95.0", astType: "ts" },
    scope: {
      owners: "named type aliases at every nesting depth, with the identifier's first byte as the owner anchor",
      references: "authored TypeReference nodes in the alias RHS, including local generic uses with identity unresolved",
      exclusions: "alias parameter declarations, constraints and defaults; typeof and import-type carriers counted separately from their included TypeReference arguments",
      arguments: "optional written angle-bracket envelope, top-level items and their original spelling",
      ranges: "half-open original UTF-8 byte offsets, sorted by occurrence then owner",
      admission: "whole-file parser diagnostics, plus argument list shape and written string literal import targets within the alias RHS",
    },
    summary, files,
  };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [typescript, oxc, sourceRoot, pin, output, ...extra] = process.argv.slice(2);
  const expectZero = extra.length === 1 && extra[0] === "--expect-zero";
  assert.ok(typescript && oxc && sourceRoot && /^[a-f0-9]{64}$/u.test(pin) && output && (!extra.length || expectZero),
    "Usage: node compare_typescript_alias_references.mjs TYPESCRIPT_DIR OXC_DIR SOURCE_ROOT SOURCE_SHA256 OUTPUT_JSON [--expect-zero]");
  const report = compareCorpus(loadTypeScript(typescript), await loadOxc(oxc), sourceRoot, pin);
  report.expectation = expectZero ? "zero_references" : "positive_references";
  writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n");
  console.log(JSON.stringify(report.summary, null, 2));
  if ((report.summary.references === 0) !== expectZero || report.summary.disagreements) process.exitCode = 1;
}
