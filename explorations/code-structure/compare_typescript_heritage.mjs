// Compare written heritage from pinned TypeScript source bytes without loading the project.
import assert from "node:assert/strict";
import { isUtf8 } from "node:buffer";
import { createHash } from "node:crypto";
import { readFileSync, readdirSync } from "node:fs";
import { extname, join, posix, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { isDeepStrictEqual } from "node:util";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { loadTypeScript, materializeHeritage, projectHeritage } from "./collect_typescript_declaration_oracle.mjs";

const extensions = new Set([".ts", ".tsx", ".mts", ".cts"]);
const oxcVersion = "0.95.0";

export async function loadOxc(packageDirectory, expectedVersion = oxcVersion) {
  const metadata = JSON.parse(readFileSync(resolve(packageDirectory, "package.json"), "utf8"));
  assert.equal(metadata.name, "oxc-parser");
  assert.equal(metadata.version, expectedVersion);
  return import(pathToFileURL(resolve(packageDirectory, metadata.main)).href);
}

function shapeOf(node) {
  if (node.type === "Identifier") return "identifier";
  while (node.type === "MemberExpression" && !node.computed && !node.optional && node.property.type === "Identifier") {
    node = node.object;
    if (node.type === "Identifier") return "qualified_name";
  }
  return "expression";
}

function between(source, comments, start, end) {
  let cursor = start;
  let spelling = "";
  for (const comment of comments) {
    if (comment.end <= start) continue;
    if (comment.start >= end) break;
    spelling += source.slice(cursor, comment.start);
    cursor = comment.end;
  }
  return (spelling + source.slice(cursor, end)).trim();
}

function authoredRelations(node, source, comments) {
  if (node.type === "TSInterfaceDeclaration") {
    return node.extends.map((target) => ({ kind: "interface_extends", ...target }));
  }
  const implementsTypes = node.implements.map((target) => ({ kind: "class_implements", ...target }));
  if (!node.superClass) return implementsTypes;
  const expression = node.superClass;
  const typeArguments = node.superTypeArguments;
  const end = typeArguments?.end ?? expression.end;
  // Oxc's ESTree class projection can omit later targets of an invalid `extends A, B`.
  const following = implementsTypes[0]?.start ?? node.body.start;
  if (between(source, comments, end, following) !== (implementsTypes.length ? "implements" : "")) return null;
  return [{ kind: "class_extends", expression, typeArguments, start: expression.start, end }, ...implementsTypes];
}

function oxcHeritageUsage({ node, parent }) {
  if (node.type === "MetaProperty" && node.meta.name === "new" && node.property.name === "target") return "new.target";
  if (node.type !== "Super") return null;
  const access = parent.node;
  if (access.type === "MemberExpression" && access.object === node && !access.optional) return "super property";
  if (access.type === "CallExpression" && access.callee === node && !access.optional) return "super call";
  return "bare super";
}

function oxcHeritageContext(occurrence, usage) {
  let arrow = false;
  let decorator = false;
  for (let child = occurrence, frame = occurrence.parent; frame; child = frame, frame = frame.parent) {
    const { node } = frame;
    const entered = child.node;
    if (node.type === "Decorator") decorator = true;
    if (node.type === "ArrowFunctionExpression") {
      arrow = true;
      continue;
    }
    if (usage === "new.target" && (node.type === "TSEnumDeclaration" || node.type === "TSModuleDeclaration")) return false;
    if (node.type === "FunctionDeclaration") return usage === "new.target";
    if (node.type === "FunctionExpression") {
      const member = frame.parent.node;
      const inParameters = node.params.includes(entered);
      if (inParameters && decorator) {
        decorator = false;
        continue;
      }
      if (member.type === "MethodDefinition" && member.value === node) {
        const constructor = member.kind === "constructor";
        if (usage === "new.target") return constructor;
        const owner = frame.parent.parent?.parent?.node;
        if (!owner?.superClass || (constructor && inParameters)) return false;
        return usage === "super property" || (constructor && !arrow);
      }
      if (member.type === "Property" && member.value === node && (member.method || member.kind !== "init")) {
        return usage === "super property";
      }
      return usage === "new.target";
    }
    if (node.type === "StaticBlock" || ((node.type === "PropertyDefinition" || node.type === "AccessorProperty") && entered === node.value)) {
      const owner = frame.parent.parent?.node;
      return usage === "super property" && !!owner?.superClass;
    }
  }
  return false;
}

function oxcPrivateHeritageErrors(oxc, filename, source, uses) {
  // Oxc's opt-in scope pass also flags unrelated bindings. Restrict admission to
  // its pinned private-name early errors overlapping a projected heritage use.
  const { errors } = oxc.parseSync(filename, source, { astType: "ts", showSemanticErrors: true });
  const privateError = /^Private (?:identifier .+ is not allowed outside class bodies|field .+ must be declared in an enclosing class|fields cannot be accessed on super)$/u;
  return errors.filter(({ message, labels }) => privateError.test(message) && labels.some(({ start, end }) =>
    uses.some((use) => start < use.end && end > use.start)));
}

/** Reuse the installed Oxc frontend. This projection uses its ESTree nodes independently. */
export function projectOxcHeritage(oxc, filename, raw) {
  const refused = (diagnostics) => ({ status: "native_rejected", diagnostics, heritage: [], excluded: {} });
  const reject = (message) => refused([{ message }]);
  if (!extensions.has(extname(filename))) return reject("Heritage projection requires TypeScript");
  if (!isUtf8(raw)) return reject("Source is not valid UTF-8");
  const source = raw.toString("utf8");
  const parsed = oxc.parseSync(filename, source, { astType: "ts" });
  if (parsed.errors.length) return refused(parsed.errors);
  const comments = [...parsed.comments].sort((left, right) => left.start - right.start);
  const excluded = { classExpression: 0, anonymousClass: 0 };
  const pending = [{ node: parsed.program, insideHeritage: false }];
  const occurrences = [];
  const privateUses = [];
  const range = ({ start, end }) => ({ start, end });
  while (pending.length) {
    const frame = pending.pop();
    const { node, insideHeritage } = frame;
    const usage = insideHeritage && oxcHeritageUsage(frame);
    if (usage && (usage === "bare super" || !oxcHeritageContext(frame, usage))) {
      return reject(`Invalid ${usage} context in heritage`);
    }
    if (insideHeritage && node.type === "PrivateIdentifier") {
      const use = frame.parent.node;
      if ((use.type === "MemberExpression" && use.property === node) ||
        (use.type === "BinaryExpression" && use.operator === "in" && use.left === node)) privateUses.push(node);
    }
    if (insideHeritage && node.type === "TSTypeParameterInstantiation" && (!node.params.length ||
      between(source, comments, node.params.at(-1).end, node.end) !== ">")) {
      return reject("Malformed heritage type argument list");
    }
    const isClass = node.type === "ClassDeclaration" || node.type === "ClassExpression";
    const isInterface = node.type === "TSInterfaceDeclaration";
    if (isClass || isInterface) {
      const unprojected = node.type === "ClassExpression" ? "classExpression" : node.id ? null : "anonymousClass";
      const targets = authoredRelations(node, source, comments);
      if (!targets) return reject("Unexpected tokens after the superclass reference");
      const last = targets.at(-1);
      if (last && between(source, comments, last.end, node.body.start) !== "") {
        return reject("Unexpected tokens after the last heritage reference");
      }
      for (const target of targets) {
        const shape = shapeOf(target.expression);
        if (shape === "expression" && target.kind !== "class_extends") return reject("Type heritage requires a written name");
        const typeArguments = target.typeArguments?.params ?? [];
        if (unprojected) {
          excluded[unprojected]++;
          continue;
        }
        occurrences.push({
          kind: target.kind, ...range(target), owner: node.id.start,
          reference: { shape, ...range(target.expression) }, typeArguments: typeArguments.map(range),
        });
      }
    }
    for (const [key, value] of Object.entries(node)) {
      const childIsInHeritage = insideHeritage || (isInterface && key === "extends") ||
        (isClass && (key === "superClass" || key === "superTypeArguments" || key === "implements"));
      if (Array.isArray(value)) {
        for (const child of value) {
          if (typeof child?.type === "string") pending.push({ node: child, parent: frame, insideHeritage: childIsInHeritage });
        }
      } else if (typeof value?.type === "string") pending.push({ node: value, parent: frame, insideHeritage: childIsInHeritage });
    }
  }
  if (privateUses.length) {
    const diagnostics = oxcPrivateHeritageErrors(oxc, filename, source, privateUses);
    if (diagnostics.length) return refused(diagnostics);
  }
  return { status: "accepted", diagnostics: [], heritage: materializeHeritage(source, occurrences), excluded };
}

function sourceFiles(root) {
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
    files: paths.length, bytes: 0, exactFiles: 0, filesWithFacts: 0, disagreements: 0, references: 0,
    withTypeArguments: 0, typeArguments: 0,
    byKind: { class_extends: 0, class_implements: 0, interface_extends: 0 },
    byShape: { identifier: 0, qualified_name: 0, expression: 0 },
    byExtension: Object.create(null),
    excluded: { classExpression: 0, anonymousClass: 0 },
  };
  const files = [];
  for (const source of paths) {
    const raw = readFileSync(join(root, source));
    const sha256 = createHash("sha256").update(raw).digest("hex");
    digest.update(`${JSON.stringify(source)}\t${sha256}\n`);
    summary.bytes += raw.length;
    const reference = projectHeritage(ts, source, raw);
    const candidate = projectOxcHeritage(oxc, source, raw);
    const file = { source, bytes: raw.length, sha256 };
    files.push(file);
    if (reference.status !== "accepted" || !isDeepStrictEqual(reference, candidate)) {
      summary.disagreements++;
      file.disagreement = { reference, candidate };
      continue;
    }
    summary.exactFiles++;
    file.heritage = candidate.heritage;
    file.excluded = candidate.excluded;
    if (file.heritage.length) summary.filesWithFacts++;
    for (const [kind, count] of Object.entries(file.excluded)) summary.excluded[kind] += count;
    const extension = extname(source);
    summary.byExtension[extension] = (summary.byExtension[extension] ?? 0) + file.heritage.length;
    for (const { kind, reference, typeArguments } of file.heritage) {
      summary.references++;
      summary.byKind[kind]++;
      summary.byShape[reference.shape]++;
      if (typeArguments.length) summary.withTypeArguments++;
      summary.typeArguments += typeArguments.length;
    }
  }
  const sourceManifestSha256 = digest.digest("hex");
  assert.equal(sourceManifestSha256, pin, "Source inventory differs from its registered digest");
  return {
    schema: 1, sourceManifestSha256,
    oracle: { name: "typescript", version: ts.version },
    candidate: { name: "oxc-parser", version: oxcVersion, astType: "ts" },
    scope: {
      owners: "named class declarations and interfaces, including nested declarations",
      references: "class extends, class implements and interface extends",
      typeArguments: "top-level authored arguments with their original text and byte ranges",
      expressions: "opaque written class extends expressions, with no target resolution",
      context: "parser diagnostics and scoped super, new.target and private-name syntax checks in heritage, including nested expressions and excluded class carriers",
      ranges: "half-open original UTF-8 byte offsets. Owner is the named declaration identifier's start",
    },
    summary, files,
  };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [typescript, oxc, sourceRoot, pin, output, ...extra] = process.argv.slice(2);
  assert.ok(typescript && oxc && sourceRoot && /^[a-f0-9]{64}$/u.test(pin) && output && !extra.length,
    "Usage: node compare_typescript_heritage.mjs TYPESCRIPT_DIR OXC_DIR SOURCE_ROOT SOURCE_SHA256 OUTPUT_JSON");
  const report = compareCorpus(loadTypeScript(typescript), await loadOxc(oxc), sourceRoot, pin);
  writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n");
  console.log(JSON.stringify(report.summary, null, 2));
  if (!report.summary.references || report.summary.disagreements) process.exitCode = 1;
}
