// Compare an extracted project tree with the standalone bounded fixture probe.
// Add --native-probe for a parser-backed executable accepting --stdin SOURCE_NAME.
// The root must already contain only the intended scopes. Symlinks are skipped.
import assert from "node:assert/strict";
import { isUtf8 } from "node:buffer";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { closeSync, mkdtempSync, openSync, readFileSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { extname, join, relative, resolve, sep } from "node:path";
import { pathToFileURL } from "node:url";
import { isDeepStrictEqual, parseArgs } from "node:util";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { loadTypeScript, projectDeclarations, projectEntities, projectImports, projectMemberKeys, projectParameterProperties } from "./collect_typescript_declaration_oracle.mjs";
import { difference } from "./native-frontends/record-comparison.mjs";

const [packageDirectory, binary, corpusRoot, language, output, ...extraArguments] = process.argv.slice(2);
const languages = new Map([
  ["javascript", new Set([".js", ".jsx", ".mjs", ".cjs"])],
  ["typescript", new Set([".ts", ".tsx", ".mts", ".cts"])],
]);
assert.ok(packageDirectory && binary && corpusRoot && languages.has(language) && output,
  "Usage: node compare_js_ts_corpus.mjs OXC_DIR PROBE CORPUS_ROOT javascript|typescript OUTPUT_JSON [options]");
const { values: options } = parseArgs({
  args: extraArguments,
  options: {
    "require-exact": { type: "boolean" },
    "typescript-oracle": { type: "string" },
    "native-probe": { type: "boolean" },
    "source-manifest-sha256": { type: "string" },
    "imports-oracle": { type: "string" },
    "authored-entities": { type: "boolean" },
    "class-members": { type: "boolean" },
  },
});
const typescript = options["typescript-oracle"] === undefined
  ? null : loadTypeScript(options["typescript-oracle"]);
assert.ok(!options["native-probe"] || typescript, "Native probe comparison requires --typescript-oracle");
assert.ok(options["imports-oracle"] === undefined || options["native-probe"],
  "Import comparison requires --native-probe");
assert.ok(!options["authored-entities"] || options["native-probe"],
  "Authored entity comparison requires --native-probe");
assert.ok(!options["class-members"] || options["native-probe"],
  "Class member comparison requires --native-probe");
const explicitJsx = options["native-probe"] && language === "javascript" ? "jsx" : undefined;
const importOracle = options["imports-oracle"] === undefined ? null
  : JSON.parse(readFileSync(options["imports-oracle"], "utf8"));
const importCases = importOracle ? new Map(importOracle.cases.map((row) => [row.source, row])) : null;
if (importOracle) {
  assert.equal(importOracle.schema, 1);
  assert.equal(importOracle.language, language);
  assert.deepEqual(importOracle.oracle, { name: "oxc-parser", version: "0.95.0", astType: "ts" });
  assert.equal(importCases.size, importOracle.cases.length, "duplicate import oracle source path");
}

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

function nativeProbe(source, raw, mode = []) {
  // Feed a private copy of the oracle bytes through a descriptor. A pipe can hang
  // while closing stdin on macOS even after Node has sent the entire input.
  const scratch = mkdtempSync(join(tmpdir(), "fdu-native-source-"));
  let result;
  try {
    const inputPath = join(scratch, "source");
    writeFileAtomicSync(inputPath, raw);
    const input = openSync(inputPath, "r");
    try {
      result = spawnSync(resolve(binary), [...mode, "--stdin", source], {
        stdio: [input, "pipe", "pipe"], encoding: "utf8", maxBuffer: 16 * 1024 * 1024, timeout: 30_000,
      });
    } finally {
      closeSync(input);
    }
  } finally {
    rmSync(scratch, { recursive: true });
  }
  if (result.error) throw result.error;
  if (result.status === 2) {
    assert.equal(result.stdout, "", `${source}: refused probe emitted facts`);
    return {
      complete: false,
      stop: { offset: 0, reason: "native probe refused source" },
      diagnostic: result.stderr.trim(),
      declarations: [], templateRaw: [], imports: [], entities: [], members: [], computedMembers: [],
      parameterProperties: [],
    };
  }
  assert.equal(result.status, 0, `${source}: ${result.stderr || result.signal}`);
  const payload = JSON.parse(result.stdout);
  if (mode.length) {
    const fields = {
      "--entities": ["entities"],
      "--member-keys": ["members", "computedMembers"],
      "--parameter-properties": ["parameterProperties"],
    }[mode[0]];
    const projected = { complete: true, stop: null };
    for (const field of fields) {
      assert.ok(Array.isArray(payload[field]), `${source}: missing native ${field} facts`);
      projected[field] = payload[field];
    }
    return projected;
  }
  const { declarations, templateRaw, imports } = payload;
  assert.ok(Array.isArray(declarations) && Array.isArray(templateRaw), `${source}: missing probe facts`);
  assert.ok(!importOracle || Array.isArray(imports), `${source}: missing probe import projection`);
  return { complete: true, stop: null, declarations, templateRaw, imports };
}

function factSummary() {
  return {
    nativeFacts: 0, matched: 0, missing: 0, extra: 0, metadataDisagreements: 0, orderMismatches: 0,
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
  if (difference.orderMismatch) total.orderMismatches++;
  total.missingPastStop += difference.missingPastStop;
  total.missingThroughStop += difference.missing.length - difference.missingPastStop;
  if (complete && !difference.missing.length && !difference.extra.length &&
      !difference.metadataDisagreements.length && !difference.orderMismatch) {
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
const importTotals = importOracle ? factSummary() : undefined;
const importCrossCheck = importOracle ? { matchedFiles: 0, matchedImports: 0 } : undefined;
const entityTotals = options["authored-entities"] ? factSummary() : undefined;
const entityKinds = options["authored-entities"] ? Object.create(null) : undefined;
const memberTotals = options["class-members"] ? factSummary() : undefined;
const memberKinds = options["class-members"] ? Object.create(null) : undefined;
const computedMemberTotals = options["class-members"] ? factSummary() : undefined;
const computedMemberKinds = options["class-members"] ? Object.create(null) : undefined;
const parameterPropertyTotals = options["class-members"] && language === "typescript" ? factSummary() : undefined;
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
  const observed = options["native-probe"] ? nativeProbe(source, raw) : probe(path, bytes);
  const result = { source, bytes, sha256, complete: observed.complete, stop: observed.stop };
  if (observed.diagnostic) result.probeDiagnostic = observed.diagnostic;
  if (importCases) {
    const reference = importCases.get(source);
    assert.ok(reference && reference.sha256 === sha256 && reference.bytes === bytes,
      `${source}: import oracle source identity differs`);
    importCases.delete(source);
    const independentlyObserved = projectImports(typescript, source, raw);
    if (independentlyObserved.status === "accepted" && isDeepStrictEqual(reference.facts, independentlyObserved.imports)) {
      importCrossCheck.matchedFiles++;
      importCrossCheck.matchedImports += independentlyObserved.imports.length;
    } else {
      result.importOracleDisagreement = { oxc: reference, typescript: independentlyObserved };
    }
    if (Array.isArray(reference.facts)) {
      result.imports = difference(reference.facts, observed.imports, observed.stop?.offset ?? bytes, true);
      accumulate(importTotals, result.imports, observed.complete);
    } else {
      result.importsUnavailable = reference.nativeErrors;
    }
  }
  const second = crossCheck ? projectDeclarations(typescript, source, raw) : null;
  if (second?.status === "native_rejected") {
    crossCheck.rejectedFiles++;
    result.declarationCrossCheck = second;
  }
  if (entityTotals) {
    const expected = projectEntities(typescript, source, raw);
    const actual = nativeProbe(source, raw, ["--entities"]);
    if (expected.status === "accepted") {
      result.authoredEntities = difference(expected.entities, actual.entities, bytes, true);
      accumulate(entityTotals, result.authoredEntities, actual.complete);
      for (const { kind } of expected.entities) entityKinds[kind] = (entityKinds[kind] ?? 0) + 1;
    } else {
      result.authoredEntityOracleDiagnostics = expected.diagnostics;
    }
    if (actual.diagnostic) result.authoredEntityProbeDiagnostic = actual.diagnostic;
  }
  if (memberTotals) {
    const expected = projectMemberKeys(typescript, source, raw);
    const actual = nativeProbe(source, raw, ["--member-keys"]);
    if (expected.status === "accepted") {
      result.classMembers = difference(expected.members, actual.members, bytes, true);
      result.computedClassMembers = difference(expected.computedMembers, actual.computedMembers, bytes, true);
      accumulate(memberTotals, result.classMembers, actual.complete);
      accumulate(computedMemberTotals, result.computedClassMembers, actual.complete);
      for (const { kind } of expected.members) memberKinds[kind] = (memberKinds[kind] ?? 0) + 1;
      for (const { kind } of expected.computedMembers) {
        computedMemberKinds[kind] = (computedMemberKinds[kind] ?? 0) + 1;
      }
    } else {
      result.classMemberOracleDiagnostics = expected.diagnostics;
    }
    if (actual.diagnostic) result.classMemberProbeDiagnostic = actual.diagnostic;
  }
  if (parameterPropertyTotals) {
    const expected = projectParameterProperties(typescript, source, raw);
    const actual = nativeProbe(source, raw, ["--parameter-properties"]);
    if (expected.status === "accepted") {
      result.parameterProperties = difference(expected.parameterProperties, actual.parameterProperties, bytes, true);
      accumulate(parameterPropertyTotals, result.parameterProperties, actual.complete);
    } else {
      result.parameterPropertyOracleDiagnostics = expected.diagnostics;
    }
    if (actual.diagnostic) result.parameterPropertyProbeDiagnostic = actual.diagnostic;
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
  const native = isUtf8(raw) ? parseSync(source, text, { astType: "ts", lang: explicitJsx }) : undefined;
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
    result[kind] = difference(wanted[kind], observed[kind], observed.stop?.offset ?? bytes, options["native-probe"]);
    accumulate(summary[kind], result[kind], observed.complete);
  }
}

const sourceManifestSha256 = manifest.digest("hex");
assert.ok(!importCases?.size && (!importOracle || importOracle.sourceManifestSha256 === sourceManifestSha256),
  "Import oracle inventory differs from compared sources");
const report = {
  schema: 1, language, oracle: { name: pkg.name, version: pkg.version, astType: "ts", lang: explicitJsx },
  candidate: options["native-probe"] ? {
    protocol: "source-bytes-stdin", executableSha256: createHash("sha256").update(readFileSync(binary)).digest("hex"),
  } : undefined,
  writtenImportComparison: importOracle ? {
    oracle: importOracle.oracle, summary: importTotals, independentCrossCheck: importCrossCheck,
  } : undefined,
  authoredEntityComparison: entityTotals ? {
    oracle: { name: "typescript", version: typescript.version },
    summary: entityTotals,
    nativeKinds: entityKinds,
  } : undefined,
  classMemberComparison: memberTotals ? {
    oracle: { name: "typescript", version: typescript.version },
    summary: memberTotals,
    nativeKinds: memberKinds,
  } : undefined,
  computedClassMemberComparison: computedMemberTotals ? {
    oracle: { name: "typescript", version: typescript.version },
    summary: computedMemberTotals,
    nativeKinds: computedMemberKinds,
  } : undefined,
  parameterPropertyComparison: parameterPropertyTotals ? {
    oracle: { name: "typescript", version: typescript.version },
    summary: parameterPropertyTotals,
  } : undefined,
  sourceManifestSha256, summary, declarationCrossCheck: crossCheck, cases,
};
writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n");
if (options["source-manifest-sha256"] !== undefined && options["source-manifest-sha256"] !== sourceManifestSha256) {
  console.error(`Source inventory differs from registered digest: ${sourceManifestSha256}`);
  process.exitCode = 1;
}
console.log(JSON.stringify(summary, null, 2));
if (importOracle) {
  console.log(JSON.stringify({ writtenImports: importTotals, importCrossCheck }, null, 2));
  if (importCrossCheck.matchedFiles !== summary.files) {
    console.error("Independent written import comparison differs or is incomplete");
    process.exitCode = 1;
  }
}
if (entityTotals) console.log(JSON.stringify({ authoredEntities: entityTotals }, null, 2));
if (memberTotals) console.log(JSON.stringify({ classMemberTotals: memberTotals, computedMemberTotals }, null, 2));
if (parameterPropertyTotals) console.log(JSON.stringify({ parameterProperties: parameterPropertyTotals }, null, 2));
if (crossCheck) {
  console.log(JSON.stringify({ declarationCrossCheck: crossCheck }, null, 2));
  if (crossCheck.matchedFiles !== summary.files) {
    console.error("Independent JavaScript or TypeScript declaration comparison differs or is incomplete");
    process.exitCode = 1;
  }
}

const requiredFacets = [summary.declarations, summary.templateRaw];
if (importTotals) requiredFacets.push(importTotals);
if (entityTotals) requiredFacets.push(entityTotals);
if (memberTotals) requiredFacets.push(memberTotals, computedMemberTotals);
if (parameterPropertyTotals) requiredFacets.push(parameterPropertyTotals);
if (options["require-exact"] && requiredFacets.some(
  (facet) => facet.exactCompleteFiles !== summary.files,
)) {
  console.error("JavaScript or TypeScript corpus projection differs or is incomplete");
  process.exitCode = 1;
}
