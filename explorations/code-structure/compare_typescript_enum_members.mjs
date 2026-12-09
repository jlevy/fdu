// Authored enum occurrences only; neither frontend resolves names or evaluates values.
import assert from "node:assert/strict";
import { isUtf8 } from "node:buffer";
import { spawnSync } from "node:child_process";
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
import { projectOxcInterfaceMembers, projectTypeScriptInterfaceMembers } from "./compare_typescript_interface_members.mjs";

const extensions = new Set([".ts", ".tsx", ".mts", ".cts"]);
const keyKinds = ["identifier", "string", "computed_string", "computed_template"];
// Oxc 0.159.0 checks declaration identifiers, not enum member names (TS2431).
const reservedTypeNames = new Set(["any", "unknown", "never", "number", "bigint", "boolean", "string", "symbol", "void", "object", "undefined"]);
const refused = (diagnostics) => ({ status: "native_rejected", diagnostics, enumMembers: [] });
const reject = (message) => refused([{ message }]);

// Coordinate conversion is shared; every selected node and range is frontend-owned.
export function materializeEnumMemberRecords(source, records) {
  const positions = records.flatMap((row) => [row.owner, ...row.span, ...row.key.span, ...(row.initializerSpan ?? [])]);
  const bytes = byteOffsets(source, positions);
  const span = (range) => range ? range.map((offset) => bytes.get(offset)) : null;
  return records.sort((left, right) => left.span[0] - right.span[0]).map((row) => ({
    ...row, owner: bytes.get(row.owner), span: span(row.span),
    key: { ...row.key, span: span(row.key.span), raw: source.slice(...row.key.span) },
    initializerSpan: span(row.initializerSpan),
  }));
}

/** Map a written enum member without imposing native-parser admission rules. */
export function typeScriptEnumMemberRecord(ts, sourceFile, declaration, member, index) {
  const computed = ts.isComputedPropertyName(member.name);
  const key = computed ? member.name.expression : member.name;
  const kind = computed ? ts.isStringLiteral(key) ? "computed_string"
    : ts.isNoSubstitutionTemplateLiteral(key) ? "computed_template" : null
    : ts.isIdentifier(key) ? "identifier" : ts.isStringLiteral(key) ? "string" : null;
  if (!kind) return null;
  const range = (node) => node ? [node.getStart(sourceFile), node.end] : null;
  return { owner: declaration.name.getStart(sourceFile), index, span: range(member),
    key: { kind, span: range(key) }, initializerSpan: range(member.initializer) };
}

/**
 * Each written member belongs to its enum declaration's identifier start and
 * zero-based ordinal. Member spans exclude commas and surrounding trivia; computed
 * key spans exclude brackets but retain quotes/backticks. Initializers exclude =
 * and retain parentheses. Duplicate names, merged declarations and nested enums
 * stay separate. No names, inferred values or constant expressions are resolved.
 */
export function projectTypeScriptEnumMembers(ts, filename, raw) {
  assert.ok(Buffer.isBuffer(raw), "Pass original UTF-8 bytes");
  if (!extensions.has(extname(filename))) return reject("Enum member projection requires TypeScript");
  // Reuse this frontend's established whole-file grammar checks. Valid interface
  // accessors are unsupported only by that projection, and do not refuse enums.
  const admission = projectTypeScriptInterfaceMembers(ts, filename, raw);
  if (admission.status === "native_rejected") return refused(admission.diagnostics);
  const { source, sourceFile, diagnostics } = parseSource(ts, filename, raw);
  if (diagnostics.length) return refused(diagnostics);
  const pending = [sourceFile], records = [];
  while (pending.length) {
    const node = pending.pop();
    if (ts.isEnumDeclaration(node)) {
      if (reservedTypeNames.has(node.name.text)) return reject("An enum declaration cannot use a reserved type name");
      const modifiers = ts.getModifiers(node) ?? [];
      const allowed = [ts.SyntaxKind.ExportKeyword, ts.SyntaxKind.DeclareKeyword, ts.SyntaxKind.ConstKeyword];
      if (ts.getDecorators(node)?.length || modifiers.some(({ kind }) => !allowed.includes(kind)) ||
        new Set(modifiers.map(({ kind }) => kind)).size !== modifiers.length ||
        modifiers.findIndex(({ kind }) => kind === ts.SyntaxKind.ExportKeyword) > 0) {
        return reject("Unsupported enum declaration modifier");
      }
      for (const [index, member] of node.members.entries()) {
        const record = typeScriptEnumMemberRecord(ts, sourceFile, node, member, index);
        if (!record) return reject("Enum keys require an identifier, string or computed literal string");
        records.push(record);
      }
    }
    ts.forEachChild(node, (child) => { pending.push(child); });
  }
  return { status: "accepted", diagnostics: [], enumMembers: materializeEnumMemberRecords(source, records) };
}

/** Independent Oxc rehearsal for the native candidate's finite wire shape. */
export function projectOxcEnumMembers(oxc, filename, raw) {
  assert.ok(Buffer.isBuffer(raw), "Pass original UTF-8 bytes");
  if (!extensions.has(extname(filename))) return reject("Enum member projection requires TypeScript");
  if (!isUtf8(raw)) return reject("Source is not valid UTF-8");
  const admission = projectOxcInterfaceMembers(oxc, filename, raw);
  if (admission.status === "native_rejected") return refused(admission.diagnostics);
  const source = raw.toString("utf8"), parsed = oxc.parseSync(filename, source, { astType: "ts" });
  if (parsed.errors.length) return refused(parsed.errors);
  const range = (node) => node ? [node.start, node.end] : null;
  const pending = [parsed.program], records = [];
  while (pending.length) {
    const node = pending.pop();
    if (node.type === "TSEnumDeclaration") {
      // The older parser admits these names. Label the explicit native grammar
      // restriction instead of claiming that Oxc 0.95.0 diagnosed the source.
      if (reservedTypeNames.has(node.id.name)) return refused([{ code: "native_0159_projection_grammar",
        message: "An enum declaration cannot use a reserved type name" }]);
      for (const [index, member] of node.body.members.entries()) {
        const key = member.id;
        const string = key.type === "Literal" && typeof key.value === "string";
        const kind = member.computed ? string ? "computed_string"
          : key.type === "TemplateLiteral" && !key.expressions.length ? "computed_template" : null
          : key.type === "Identifier" ? "identifier" : string ? "string" : null;
        if (!kind) return reject("Enum keys require an identifier, string or computed literal string");
        records.push({ owner: node.id.start, index, span: range(member),
          key: { kind, span: range(key) }, initializerSpan: range(member.initializer) });
      }
    }
    for (const key of oxc.visitorKeys[node.type] ?? []) {
      const value = node[key];
      if (Array.isArray(value)) pending.push(...value.filter(Boolean));
      else if (value) pending.push(value);
    }
  }
  return { status: "accepted", diagnostics: [], enumMembers: materializeEnumMemberRecords(source, records) };
}

/** Send unchanged originals to the native candidate; refusals cannot emit facts. */
export function projectNativeEnumMembers(probe, filename, raw, execute = spawnSync) {
  const result = execute(probe, ["--enum-members", "--stdin", filename], {
    input: raw, encoding: "utf8", timeout: 30_000, maxBuffer: 32 * 1024 * 1024,
  });
  if (result.error) throw result.error;
  if (result.status === 2) {
    assert.equal(result.stdout, "", "Native refusal emitted partial enum-member facts");
    assert.ok(result.stderr.trim(), "Native refusal has no diagnostic");
    return reject(result.stderr.trim());
  }
  assert.equal(result.status, 0, result.stderr || `Native candidate terminated: ${result.signal}`);
  assert.equal(result.stderr, "", "Native success emitted unexpected diagnostics");
  return JSON.parse(result.stdout);
}

/** Empty original files remain in the exact per-file and per-occurrence comparison. */
export function compareEnumMemberSources(ts, sources, pin, candidate) {
  assert.ok(sources.length, "No TypeScript originals supplied");
  const paths = sources.map(({ source }) => source);
  assert.equal(new Set(paths).size, paths.length, "Duplicate source path");
  assert.deepEqual(paths, [...paths].sort(), "Source inventory must be sorted");
  const digest = createHash("sha256");
  const summary = { files: sources.length, exactFiles: 0, filesWithMembers: 0, members: 0, withInitializers: 0,
    disagreements: 0, byKeyKind: Object.fromEntries(keyKinds.map((kind) => [kind, 0])) };
  const files = sources.map(({ source, raw }) => {
    const sha256 = createHash("sha256").update(raw).digest("hex");
    digest.update(`${JSON.stringify(source)}\t${sha256}\n`);
    const reference = projectTypeScriptEnumMembers(ts, source, raw), observed = candidate(source, raw);
    const file = { source, bytes: raw.length, sha256 };
    if (reference.enumMembers.length) summary.filesWithMembers++;
    for (const row of reference.enumMembers) {
      summary.members++;
      summary.withInitializers += Number(!!row.initializerSpan);
      summary.byKeyKind[row.key.kind]++;
    }
    if (reference.status !== "accepted" || !isDeepStrictEqual(reference, observed)) {
      summary.disagreements++;
      file.disagreement = { reference, candidate: observed };
    } else {
      summary.exactFiles++;
      file.enumMembers = reference.enumMembers;
    }
    return file;
  });
  const sourceManifestSha256 = digest.digest("hex");
  assert.equal(sourceManifestSha256, pin, "Source inventory differs from its registered digest");
  return { schema: 1, projection: "typescript-enum-members", sourceManifestSha256,
    oracle: { name: "typescript", version: ts.version }, summary, files };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [typescript, oxcDirectory, root, pin, output, flag, nativeProbe, ...extra] = process.argv.slice(2);
  assert.ok(typescript && oxcDirectory && root && /^[a-f0-9]{64}$/u.test(pin) && output && !extra.length &&
    ((!flag && !nativeProbe) || (flag === "--native-probe" && nativeProbe)),
  "Usage: node compare_typescript_enum_members.mjs TYPESCRIPT_DIR OXC_DIR SOURCE_ROOT SOURCE_SHA256 OUTPUT_JSON [--native-probe JAVASCRIPT_PROBE]");
  const oxc = nativeProbe ? null : await loadOxc(oxcDirectory);
  const sources = sourceFiles(root).map((source) => ({ source, raw: readFileSync(join(root, source)) }));
  const report = compareEnumMemberSources(loadTypeScript(typescript), sources, pin,
    (source, raw) => nativeProbe ? projectNativeEnumMembers(resolve(nativeProbe), source, raw)
      : projectOxcEnumMembers(oxc, source, raw));
  report.candidate = nativeProbe ? {
    name: "javascript-probe", oxcVersion: "0.159.0", mode: "native",
    sha256: createHash("sha256").update(readFileSync(nativeProbe)).digest("hex"),
  } : { name: "oxc-parser", version: "0.95.0", astType: "ts", mode: "rehearsal" };
  writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n");
  console.log(JSON.stringify(report.summary, null, 2));
  if (report.summary.disagreements) process.exitCode = 1;
}
