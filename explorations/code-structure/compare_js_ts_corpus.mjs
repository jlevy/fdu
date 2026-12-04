// Compare an extracted project tree with the standalone bounded fixture probe.
// node compare_js_ts_corpus.mjs OXC_DIR PROBE CORPUS_ROOT javascript|typescript OUTPUT_JSON [--require-exact] [--typescript-oracle DIR]
// The root must already contain only the intended scopes. Symlinks are skipped.
import assert from "node:assert/strict";
import { isUtf8 } from "node:buffer";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { closeSync, openSync, readFileSync, readdirSync } from "node:fs";
import { extname, relative, resolve, sep } from "node:path";
import { pathToFileURL } from "node:url";
import { isDeepStrictEqual, parseArgs } from "node:util";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { loadTypeScript, projectDeclarations } from "./collect_typescript_declaration_oracle.mjs";

const [packageDirectory, binary, corpusRoot, language, output, ...extraArguments] = process.argv.slice(2);
const languages = new Map([
  ["javascript", new Set([".js", ".jsx", ".mjs", ".cjs"])],
  ["typescript", new Set([".ts", ".tsx", ".mts", ".cts"])],
]);
assert.ok(packageDirectory && binary && corpusRoot && languages.has(language) && output,
  "Usage: node compare_js_ts_corpus.mjs OXC_DIR PROBE CORPUS_ROOT javascript|typescript OUTPUT_JSON [--require-exact] [--typescript-oracle DIR]");
const { values: options } = parseArgs({
  args: extraArguments,
  options: { "require-exact": { type: "boolean" }, "typescript-oracle": { type: "string" } },
});
const typescript = options["typescript-oracle"] === undefined
  ? null : loadTypeScript(options["typescript-oracle"]);

const pkg = JSON.parse(readFileSync(resolve(packageDirectory, "package.json"), "utf8"));
assert.equal(pkg.name, "oxc-parser");
assert.equal(pkg.version, "0.95.0");
const { parseSync } = await import(pathToFileURL(resolve(packageDirectory, pkg.main)).href);

function sourceFiles(root, extensions) {
  const files = [];
  const directories = [root];
  while (directories.length) {
    const directory = directories.pop();
    for (const entry of readdirSync(directory, { withFileTypes: true })) {
      const path = resolve(directory, entry.name);
      if (entry.isDirectory()) directories.push(path);
      else if (entry.isFile() && extensions.has(extname(entry.name))) files.push(path);
    }
  }
  return files.sort();
}

function project(source, program) {
  const declarations = [];
  const templateRaw = [];
  const byte = (offset) => Buffer.byteLength(source.slice(0, offset));
  const nameFact = (kind, id) => ({ kind, name: id.name, start: byte(id.start), end: byte(id.end) });
  let overload;
  for (const wrapper of program.body) {
    const node = wrapper.type === "ExportNamedDeclaration" || wrapper.type === "ExportDefaultDeclaration"
      ? wrapper.declaration : wrapper;
    if ((node?.type === "TSDeclareFunction" || node?.type === "FunctionDeclaration") && node.id) {
      const fact = nameFact("function", node.id);
      const role = node.type === "TSDeclareFunction" ? "signature" : "implementation";
      const group = overload?.name === fact.name ? overload.group : fact.start;
      declarations.push({ ...fact, group, role });
      overload = role === "signature" ? { name: fact.name, group } : undefined;
      continue;
    }
    overload = undefined;
    if (node?.type === "VariableDeclaration") {
      for (const { id, init } of node.declarations) {
        if (id.type === "Identifier" && init?.type === "ArrowFunctionExpression" && init.typeParameters) {
          declarations.push(nameFact("generic_arrow", id));
        }
      }
    }
  }

  const pending = [program];
  while (pending.length) {
    const node = pending.pop();
    if (!node || typeof node !== "object") continue;
    if (node.type === "TemplateElement") {
      // The pinned TS AST convention includes delimiters in both source dialects.
      const start = node.start + 1;
      const end = node.end - (node.tail ? 1 : 2);
      assert.equal(source.slice(start, end).replace(/\r\n?/gu, "\n"), node.value.raw);
      templateRaw.push({ kind: "template_raw", start: byte(start), end: byte(end) });
    }
    for (const value of Object.values(node)) {
      if (Array.isArray(value)) {
        for (let index = value.length - 1; index >= 0; index--) pending.push(value[index]);
      } else if (value && typeof value === "object") {
        pending.push(value);
      }
    }
  }
  templateRaw.sort((left, right) => left.start - right.start || left.end - right.end);
  return { declarations, templateRaw };
}

function probe(path, bytes) {
  // The probe may stop early. A file descriptor avoids writing to its closed stdin.
  const input = openSync(path, "r");
  let result;
  try {
    result = spawnSync(resolve(binary), [], {
      stdio: [input, "pipe", "pipe"], encoding: "utf8", maxBuffer: 16 * 1024 * 1024,
    });
  } finally {
    closeSync(input);
  }
  if (result.error) throw result.error;
  assert.ok(result.status === 0 || result.status === 2, `${path}: ${result.stderr || result.signal}`);
  const records = result.stdout.split("\n").filter(Boolean).map((line) => JSON.parse(line));
  const terminal = records.filter(({ kind }) => kind === "complete");
  const complete = result.status === 0;
  let stop = null;
  if (complete) {
    assert.deepEqual(terminal, [{ kind: "complete", bytes }], path);
    assert.equal(records.at(-1).kind, "complete", path);
    assert.equal(result.stderr, "", path);
  } else {
    assert.equal(terminal.length, 0, path);
    const diagnostic = /^TypeScript fixture probe: at byte (\d+): (.+)\r?\n?$/u.exec(result.stderr);
    assert.ok(diagnostic, `${path}: need an offset-reporting probe: ${result.stderr}`);
    stop = { offset: Number(diagnostic[1]), reason: diagnostic[2] };
    assert.ok(Number.isSafeInteger(stop.offset) && stop.offset <= bytes, path);
  }
  return {
    complete,
    stop,
    declarations: records.filter(({ kind }) => kind === "function" || kind === "generic_arrow"),
    templateRaw: records.filter(({ kind }) => kind === "template_raw"),
  };
}

function difference(wanted, actual, stopOffset) {
  const key = ({ kind, name, start, end }) => JSON.stringify([kind, name, start, end]);
  const expected = new Map(wanted.map((fact) => [key(fact), fact]));
  assert.equal(expected.size, wanted.length, "duplicate native identity");
  const extra = [];
  const metadataDisagreements = [];
  let matched = 0;
  for (const fact of actual) {
    const identity = key(fact);
    const native = expected.get(identity);
    if (native === undefined) {
      extra.push(fact);
    } else {
      matched++;
      expected.delete(identity);
      if (fact.group !== native.group || fact.role !== native.role) {
        metadataDisagreements.push({ probe: fact, native });
      }
    }
  }
  const missing = [...expected.values()];
  return {
    nativeFacts: wanted.length, matched, missing, extra, metadataDisagreements,
    missingPastStop: missing.filter(({ end }) => end > stopOffset).length,
  };
}

function factSummary() {
  return {
    nativeFacts: 0, matched: 0, missing: 0, extra: 0, metadataDisagreements: 0,
    missingPastStop: 0, missingThroughStop: 0, exactCompleteFiles: 0,
    exactCompleteFilesWithFacts: 0, observedOnNativeRejectedFiles: 0,
  };
}

function accumulate(total, difference, complete) {
  total.nativeFacts += difference.nativeFacts;
  total.matched += difference.matched;
  total.missing += difference.missing.length;
  total.extra += difference.extra.length;
  total.metadataDisagreements += difference.metadataDisagreements.length;
  total.missingPastStop += difference.missingPastStop;
  total.missingThroughStop += difference.missing.length - difference.missingPastStop;
  if (complete && !difference.missing.length && !difference.extra.length && !difference.metadataDisagreements.length) {
    total.exactCompleteFiles++;
    if (difference.nativeFacts) total.exactCompleteFilesWithFacts++;
  }
}

const root = resolve(corpusRoot);
const files = sourceFiles(root, languages.get(language));
assert.ok(files.length, `No ${language} source files under ${root}`);
const manifest = createHash("sha256");
const summary = {
  files: files.length, bytes: 0, consumedBytes: 0, completeFiles: 0, partialFiles: 0,
  nativeAcceptedFiles: 0, nativeRejectedFiles: 0, projectionErrorFiles: 0,
  stopReasons: Object.create(null), declarations: factSummary(), templateRaw: factSummary(),
};
const crossCheck = typescript ? {
  oracle: { name: "typescript", version: typescript.version, diagnostics: "syntactic" },
  matchedFiles: 0, matchedDeclarations: 0, rejectedFiles: 0, differingFiles: 0,
} : undefined;
const cases = [];
for (const path of files) {
  const source = relative(root, path).split(sep).join("/");
  const raw = readFileSync(path);
  const bytes = raw.length;
  const sha256 = createHash("sha256").update(raw).digest("hex");
  manifest.update(`${JSON.stringify(source)}\t${sha256}\n`);
  const observed = probe(path, bytes);
  const result = { source, bytes, sha256, complete: observed.complete, stop: observed.stop };
  const second = crossCheck ? projectDeclarations(typescript, source, raw) : null;
  if (second?.status === "native_rejected") {
    crossCheck.rejectedFiles++;
    result.declarationCrossCheck = second;
  }
  cases.push(result);
  summary.bytes += bytes;
  summary.consumedBytes += observed.stop?.offset ?? bytes;
  if (observed.complete) summary.completeFiles++;
  else {
    summary.partialFiles++;
    const { reason } = observed.stop;
    summary.stopReasons[reason] = (summary.stopReasons[reason] ?? 0) + 1;
  }
  const text = raw.toString("utf8");
  const native = isUtf8(raw) ? parseSync(source, text, { astType: "ts" }) : undefined;
  if (!native || native.errors.length) {
    if (second?.status === "accepted") result.declarationCrossCheck = second;
    summary.nativeRejectedFiles++;
    result.nativeErrors = native?.errors ?? [{ message: "source is not valid UTF-8" }];
    result.observedOnNativeRejectedFile = {
      declarations: observed.declarations, templateRaw: observed.templateRaw,
    };
    summary.declarations.observedOnNativeRejectedFiles += observed.declarations.length;
    summary.templateRaw.observedOnNativeRejectedFiles += observed.templateRaw.length;
    continue;
  }
  summary.nativeAcceptedFiles++;
  let wanted;
  try {
    wanted = project(text, native.program);
  } catch (error) {
    summary.projectionErrorFiles++;
    result.projectionError = String(error);
    if (second?.status === "accepted") result.declarationCrossCheck = second;
    continue;
  }
  if (second?.status === "accepted") {
    if (isDeepStrictEqual(wanted.declarations, second.declarations)) {
      crossCheck.matchedFiles++;
      crossCheck.matchedDeclarations += second.declarations.length;
      result.declarationCrossCheck = { status: "matched", count: second.declarations.length };
    } else {
      crossCheck.differingFiles++;
      result.declarationCrossCheck = {
        status: "mismatch", oxc: wanted.declarations, typescript: second.declarations,
      };
    }
  }
  for (const kind of ["declarations", "templateRaw"]) {
    result[kind] = difference(wanted[kind], observed[kind], observed.stop?.offset ?? bytes);
    accumulate(summary[kind], result[kind], observed.complete);
  }
}

const report = {
  schema: 1, language, oracle: { name: pkg.name, version: pkg.version, astType: "ts" },
  sourceManifestSha256: manifest.digest("hex"), summary, declarationCrossCheck: crossCheck, cases,
};
writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n");
console.log(JSON.stringify(summary, null, 2));
if (crossCheck) {
  console.log(JSON.stringify({ declarationCrossCheck: crossCheck }, null, 2));
  if (crossCheck.matchedFiles !== summary.files) {
    console.error("Independent JavaScript or TypeScript declaration comparison differs or is incomplete");
    process.exitCode = 1;
  }
}

if (options["require-exact"] && [summary.declarations, summary.templateRaw].some(
  (facet) => facet.exactCompleteFiles !== summary.files,
)) {
  console.error("JavaScript or TypeScript corpus projection differs or is incomplete");
  process.exitCode = 1;
}
