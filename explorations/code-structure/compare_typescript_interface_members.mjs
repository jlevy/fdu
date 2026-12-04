// Authored interface members only. The Oxc rehearsal never receives compiler facts.
import assert from "node:assert/strict";
import { isUtf8 } from "node:buffer";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { extname, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { isDeepStrictEqual } from "node:util";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { byteOffsets } from "./compare_javascript_commonjs_requires.mjs";
import { loadTypeScript, parseSource } from "./collect_typescript_declaration_oracle.mjs";
import { sourceFiles } from "./compare_typescript_alias_references.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";

const extensions = new Set([".ts", ".tsx", ".mts", ".cts"]);
const memberKinds = ["property", "method", "call", "construct", "index"];
const refused = (diagnostics, status = "native_rejected") => ({ status, diagnostics, interfaceMembers: [] });
const reject = (message, status) => refused([{ message }], status);

// Only coordinate conversion is shared. Selection, kinds, flags and ranges come
// independently from each frontend. No declaration or member names are resolved.
function materialize(source, records) {
  const positions = [];
  for (const record of records) {
    positions.push(record.owner, ...record.span);
    if (record.key) positions.push(...record.key.span);
    if (record.typeSpan) positions.push(...record.typeSpan);
  }
  const bytes = byteOffsets(source, positions);
  const span = (range) => range ? range.map((offset) => bytes.get(offset)) : null;
  return records.sort((left, right) => left.span[0] - right.span[0]).map((record) => ({
    ...record, owner: bytes.get(record.owner), span: span(record.span),
    key: record.key ? { ...record.key, span: span(record.key.span), raw: source.slice(...record.key.span) } : null,
    typeSpan: span(record.typeSpan),
  }));
}

// The compiler defers these written-grammar errors to its checker. Do not use
// semantic diagnostics: unresolved types and declaration merging are not errors
// in this projection. Apply these checks to type literals too, because Oxc's
// parser rejects a malformed nested type member before producing any file facts.
function typeMemberGrammar(ts, member) {
  const property = ts.isPropertySignature(member);
  const index = ts.isIndexSignatureDeclaration(member);
  const modifiers = ts.getModifiers(member) ?? [];
  if (modifiers.length > 1 || modifiers.some(({ kind }) => kind !== ts.SyntaxKind.ReadonlyKeyword || !(property || index))) {
    return "Only one readonly modifier on a property or index signature is supported";
  }
  if (ts.getDecorators(member)?.length || member.initializer || member.body) {
    return "A type member cannot have decorators, an initializer or an implementation";
  }
  if (ts.isSetAccessorDeclaration(member) && member.type) return "A setter cannot have a return annotation";
  if (index) {
    const parameters = member.parameters;
    if (parameters.length !== 1 || !member.type) return "An index signature requires one parameter and a type annotation";
    const parameter = parameters[0];
    if (!ts.isIdentifier(parameter.name) || !parameter.type || parameter.questionToken || parameter.dotDotDotToken ||
      parameter.initializer || parameter.modifiers?.length) return "Unsupported index signature parameter syntax";
  }
  for (const [index, parameter] of (member.parameters ?? []).entries()) {
    if (parameter.dotDotDotToken && (index !== member.parameters.length - 1 || parameter.questionToken || parameter.initializer)) {
      return "A rest parameter must be last and cannot be optional or initialized";
    }
  }
  return null;
}

/**
 * Independently collect immediate members of every named interface declaration.
 * Owner is its identifier start; index is the written member ordinal. The member
 * envelope includes a written delimiter. Keys preserve spelling (computed keys
 * exclude brackets and edge trivia); typeSpan excludes the colon. Call, construct
 * and index signatures have null keys. Overloads and merged declarations remain
 * separate occurrences. Type-literal/class members and inherited or inferred
 * members are not projected. Direct interface accessors refuse the whole result.
 */
export function projectTypeScriptInterfaceMembers(ts, filename, raw) {
  assert.ok(Buffer.isBuffer(raw), "Pass original UTF-8 bytes");
  if (!extensions.has(extname(filename))) return reject("Interface member projection requires TypeScript");
  const { source, sourceFile, diagnostics } = parseSource(ts, filename, raw);
  if (diagnostics.length) return refused(diagnostics);
  const kinds = new Map([
    [ts.SyntaxKind.PropertySignature, "property"], [ts.SyntaxKind.MethodSignature, "method"],
    [ts.SyntaxKind.CallSignature, "call"], [ts.SyntaxKind.ConstructSignature, "construct"],
    [ts.SyntaxKind.IndexSignature, "index"],
  ]);
  const range = (node) => node ? [node.getStart(sourceFile), node.end] : null;
  const pending = [sourceFile];
  const records = [];
  let unsupported = false;
  while (pending.length) {
    const node = pending.pop();
    const isInterface = ts.isInterfaceDeclaration(node);
    if (isInterface || ts.isTypeLiteralNode(node)) {
      for (const [index, member] of node.members.entries()) {
        const error = typeMemberGrammar(ts, member);
        if (error) return reject(error);
        if (!isInterface) continue;
        const kind = kinds.get(member.kind);
        if (!kind) {
          unsupported = true;
          continue;
        }
        const computed = member.name && ts.isComputedPropertyName(member.name);
        const key = computed ? member.name.expression : member.name;
        const keyKind = !key ? null : computed ? "computed" : ts.isIdentifier(key) ? "identifier"
          : ts.isStringLiteral(key) ? "string" : ts.isNumericLiteral(key) ? "number" : null;
        if (key && !keyKind) {
          unsupported = true;
          continue;
        }
        records.push({
          kind, owner: node.name.getStart(sourceFile), index, span: range(member),
          key: key ? { kind: keyKind, span: range(key) } : null,
          optional: !!member.questionToken,
          readonly: !!ts.getModifiers(member)?.some(({ kind }) => kind === ts.SyntaxKind.ReadonlyKeyword),
          typeSpan: range(member.type),
        });
      }
    }
    ts.forEachChild(node, (child) => { pending.push(child); });
  }
  if (unsupported) return reject("Unsupported interface accessor or member key", "unsupported_member");
  return { status: "accepted", diagnostics: [], interfaceMembers: materialize(source, records) };
}

/** Oxc-only rehearsal for the future native candidate, with the same finite wire shape. */
export function projectOxcInterfaceMembers(oxc, filename, raw) {
  assert.ok(Buffer.isBuffer(raw), "Pass original UTF-8 bytes");
  if (!extensions.has(extname(filename))) return reject("Interface member projection requires TypeScript");
  if (!isUtf8(raw)) return reject("Source is not valid UTF-8");
  const source = raw.toString("utf8");
  const parsed = oxc.parseSync(filename, source, { astType: "ts" });
  if (parsed.errors.length) return refused(parsed.errors);
  const kinds = new Map([
    ["TSPropertySignature", "property"], ["TSMethodSignature", "method"],
    ["TSCallSignatureDeclaration", "call"], ["TSConstructSignatureDeclaration", "construct"],
    ["TSIndexSignature", "index"],
  ]);
  const range = (node) => node ? [node.start, node.end] : null;
  const pending = [parsed.program];
  const records = [];
  let unsupported = false;
  while (pending.length) {
    const node = pending.pop();
    if (node.type === "TSInterfaceDeclaration") {
      for (const [index, member] of node.body.body.entries()) {
        const kind = kinds.get(member.type);
        if (!kind || (member.type === "TSMethodSignature" && member.kind !== "method")) {
          unsupported = true;
          continue;
        }
        const key = member.key;
        const keyKind = !key ? null : member.computed ? "computed" : key.type === "Identifier" ? "identifier"
          : key.type === "Literal" && typeof key.value === "string" ? "string"
            : key.type === "Literal" && typeof key.value === "number" ? "number" : null;
        if (key && !keyKind) {
          unsupported = true;
          continue;
        }
        records.push({
          kind, owner: node.id.start, index, span: range(member),
          key: key ? { kind: keyKind, span: range(key) } : null,
          optional: !!member.optional, readonly: !!member.readonly,
          typeSpan: range((member.typeAnnotation ?? member.returnType)?.typeAnnotation),
        });
      }
    }
    for (const key of oxc.visitorKeys[node.type] ?? []) {
      const value = node[key];
      if (Array.isArray(value)) pending.push(...value.filter(Boolean));
      else if (value) pending.push(value);
    }
  }
  if (unsupported) return reject("Unsupported interface accessor or member key", "unsupported_member");
  return { status: "accepted", diagnostics: [], interfaceMembers: materialize(source, records) };
}

/** Compare each original file, preserving empty files, duplicate occurrences and order. */
export function compareInterfaceMemberSources(ts, sources, pin, candidate) {
  assert.ok(sources.length, "No TypeScript originals supplied");
  const paths = sources.map(({ source }) => source);
  assert.equal(new Set(paths).size, paths.length, "Duplicate source path");
  assert.deepEqual(paths, [...paths].sort(), "Source inventory must be sorted");
  const digest = createHash("sha256");
  const summary = {
    files: sources.length, exactFiles: 0, filesWithMembers: 0, members: 0, disagreements: 0,
    byKind: Object.fromEntries(memberKinds.map((kind) => [kind, 0])),
  };
  const files = sources.map(({ source, raw }) => {
    const sha256 = createHash("sha256").update(raw).digest("hex");
    digest.update(`${JSON.stringify(source)}\t${sha256}\n`);
    const reference = projectTypeScriptInterfaceMembers(ts, source, raw);
    const observed = candidate(source, raw);
    const file = { source, bytes: raw.length, sha256 };
    // Count the reference denominator even when a candidate omits or changes it.
    if (reference.interfaceMembers.length) summary.filesWithMembers++;
    for (const { kind } of reference.interfaceMembers) {
      summary.members++;
      summary.byKind[kind]++;
    }
    if (reference.status !== "accepted" || !isDeepStrictEqual(reference, observed)) {
      summary.disagreements++;
      file.disagreement = { reference, candidate: observed };
      return file;
    }
    summary.exactFiles++;
    file.interfaceMembers = reference.interfaceMembers;
    return file;
  });
  const sourceManifestSha256 = digest.digest("hex");
  assert.equal(sourceManifestSha256, pin, "Source inventory differs from its registered digest");
  return { schema: 1, projection: "typescript-interface-members", sourceManifestSha256,
    oracle: { name: "typescript", version: ts.version }, summary, files };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [typescript, oxcDirectory, root, pin, output, ...extra] = process.argv.slice(2);
  assert.ok(typescript && oxcDirectory && root && /^[a-f0-9]{64}$/u.test(pin) && output && !extra.length,
    "Usage: node compare_typescript_interface_members.mjs TYPESCRIPT_DIR OXC_DIR SOURCE_ROOT SOURCE_SHA256 OUTPUT_JSON");
  const oxc = await loadOxc(oxcDirectory);
  const sources = sourceFiles(root).map((source) => ({ source, raw: readFileSync(join(root, source)) }));
  const report = compareInterfaceMemberSources(loadTypeScript(typescript), sources, pin,
    (source, raw) => projectOxcInterfaceMembers(oxc, source, raw));
  report.candidate = { name: "oxc-parser", version: "0.95.0", astType: "ts", mode: "rehearsal" };
  writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n");
  console.log(JSON.stringify(report.summary, null, 2));
  if (!report.summary.members || report.summary.disagreements) process.exitCode = 1;
}
