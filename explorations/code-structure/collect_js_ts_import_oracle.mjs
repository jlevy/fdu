// Collect native references to written module specifiers from a scoped source archive.
// node collect_js_ts_import_oracle.mjs OXC_DIR CORPUS_ROOT javascript|typescript OUTPUT_JSON
// The input is parsed without loading modules. Dynamic imports contribute a quoted
// string, optionally parenthesized. Symlinks, require calls and import types are omitted.
import assert from "node:assert/strict";
import { isUtf8 } from "node:buffer";
import { createHash } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";
import { extname, relative, resolve, sep } from "node:path";
import { pathToFileURL } from "node:url";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";

const [packageDirectory, corpusRoot, language, output, ...extraArguments] = process.argv.slice(2);
const languages = new Map([
  ["javascript", new Set([".js", ".jsx", ".mjs", ".cjs"])],
  ["typescript", new Set([".ts", ".tsx", ".mts", ".cts"])],
]);
assert.ok(packageDirectory && corpusRoot && languages.has(language) && output && !extraArguments.length,
  "Usage: node collect_js_ts_import_oracle.mjs OXC_DIR CORPUS_ROOT javascript|typescript OUTPUT_JSON");

const pkg = JSON.parse(readFileSync(resolve(packageDirectory, "package.json"), "utf8"));
assert.equal(pkg.name, "oxc-parser");
assert.equal(pkg.version, "0.95.0");
const { parseSync } = await import(pathToFileURL(resolve(packageDirectory, pkg.main)).href);

function sourceFiles(root, extensions) {
  const paths = [];
  const directories = [root];
  while (directories.length) {
    const directory = directories.pop();
    for (const entry of readdirSync(directory, { withFileTypes: true })) {
      const path = resolve(directory, entry.name);
      if (entry.isDirectory()) directories.push(path);
      else if (entry.isFile() && extensions.has(extname(entry.name))) paths.push(path);
    }
  }
  return paths.sort();
}

const occurrenceKinds = new Map([
  ["ImportDeclaration", "static_import"],
  ["ExportNamedDeclaration", "export_from"],
  ["ExportAllDeclaration", "export_from"],
  ["ImportExpression", "dynamic_import"],
]);

function project(buffer, source, program) {
  const facts = [];
  const pending = [program];
  while (pending.length) {
    const node = pending.pop();
    const kind = occurrenceKinds.get(node.type);
    let literal = node.source;
    if (kind === "dynamic_import") {
      while (literal?.type === "ParenthesizedExpression") literal = literal.expression;
    }
    if (kind && literal?.type === "Literal" && typeof literal.value === "string") {
      const start = Buffer.byteLength(source.slice(0, literal.start));
      const end = Buffer.byteLength(source.slice(0, literal.end));
      const raw = buffer.subarray(start, end).toString("utf8");
      assert.equal(raw, literal.raw, "literal raw spelling must reproduce the original byte span");
      facts.push({ kind, start, end, raw, specifier: literal.value,
        statementTypeOnly: node.importKind === "type" || node.exportKind === "type" });
    }
    for (const value of Object.values(node)) {
      if (Array.isArray(value)) {
        for (const child of value) if (typeof child?.type === "string") pending.push(child);
      } else if (typeof value?.type === "string") {
        pending.push(value);
      }
    }
  }
  return facts.sort((a, b) => a.start - b.start || a.end - b.end);
}

const root = resolve(corpusRoot);
const files = sourceFiles(root, languages.get(language));
assert.ok(files.length, `No ${language} source files under ${root}`);
const manifest = createHash("sha256");
const summary = {
  files: files.length, bytes: 0, nativeAcceptedFiles: 0, nativeRejectedFiles: 0, filesWithFacts: 0,
  facts: { static_import: 0, export_from: 0, dynamic_import: 0 }, statementTypeOnly: 0,
};
const cases = [];
for (const path of files) {
  const source = relative(root, path).split(sep).join("/");
  const buffer = readFileSync(path);
  const bytes = buffer.length;
  const sha256 = createHash("sha256").update(buffer).digest("hex");
  manifest.update(`${JSON.stringify(source)}\t${sha256}\n`);
  summary.bytes += bytes;
  const text = buffer.toString("utf8");
  const native = isUtf8(buffer) ? parseSync(source, text, { astType: "ts" }) : undefined;
  if (!native || native.errors.length) {
    summary.nativeRejectedFiles++;
    cases.push({ source, bytes, sha256, nativeErrors: native?.errors ?? [{ message: "invalid UTF-8" }] });
    continue;
  }
  summary.nativeAcceptedFiles++;
  const facts = project(buffer, text, native.program);
  if (facts.length) summary.filesWithFacts++;
  for (const fact of facts) {
    summary.facts[fact.kind]++;
    if (fact.statementTypeOnly) summary.statementTypeOnly++;
  }
  cases.push({ source, bytes, sha256, facts });
}

const report = {
  schema: 1, language, oracle: { name: pkg.name, version: pkg.version, astType: "ts" },
  fduExtraction: "unmeasured", targetResolution: "unmeasured",
  span: "half-open UTF-8 byte range including the quotes",
  sourceManifestSha256: manifest.digest("hex"), summary, cases,
};
writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n");
console.log(JSON.stringify(summary, null, 2));
