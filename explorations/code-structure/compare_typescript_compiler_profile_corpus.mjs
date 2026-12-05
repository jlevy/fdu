// Compare original, byte-pinned compiler-profile members with a native candidate.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { lstatSync, readFileSync, realpathSync } from "node:fs";
import { basename, dirname, extname, isAbsolute, relative, resolve, sep } from "node:path";
import { pathToFileURL } from "node:url";
import { isDeepStrictEqual } from "node:util";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { sourceFiles } from "./compare_typescript_alias_references.mjs";
import { projectCompilerProfileMembers } from "./compare_typescript_compiler_profile.mjs";
import { projectNativeEnumMembers } from "./compare_typescript_enum_members.mjs";
import { projectNativeInterfaceMembers } from "./compare_typescript_interface_members.mjs";
import { classifyNativeRun } from "./native-frontends/entity-pair.mjs";

const facets = [
  { name: "interfaces", field: "interfaceMembers", extra: ["kind", "optional", "readonly", "typeSpan"],
    kinds: new Set(["property", "method", "call", "construct", "index"]),
    keys: new Set(["identifier", "string", "number", "computed"]) },
  { name: "enums", field: "enumMembers", extra: ["initializerSpan"],
    keys: new Set(["identifier", "string", "computed_string", "computed_template"]) },
];
const extensions = new Set([".ts", ".tsx", ".mts", ".cts"]);
const nativeFacetStatuses = new Set(["accepted", "unsupported_member", "native_rejected"]);
const comparisonResults = ["exact", "withheld", "disagreement", "native_error"];
const admissionResults = ["exact", "agreed_refusal", "disagreement", "native_error"];
const digest = (value) => createHash("sha256").update(value).digest("hex");

// Canonicalize object keys without changing the authored occurrence order.
function canonicalJson(value) {
  return JSON.stringify(value, (_key, entry) => entry && typeof entry === "object" && !Array.isArray(entry)
    ? Object.fromEntries(Object.keys(entry).sort().map((key) => [key, entry[key]]))
    : entry);
}

function inside(root, path) {
  const remainder = relative(root, path);
  return remainder !== ".." && !remainder.startsWith(`..${sep}`) && !isAbsolute(remainder);
}

export function pinInventory(paths, pin, readSource) {
  assert.match(pin, /^[a-f0-9]{64}$/u, "Registered source manifest SHA-256 required");
  assert.ok(paths.length, "No TypeScript originals supplied");
  assert.deepEqual(paths, [...new Set(paths)].sort(), "Source paths must be sorted and unique");
  const manifest = createHash("sha256");
  const inventory = paths.map((source) => {
    assert.ok(typeof source === "string" && !source.includes("\\") && !source.includes("\0") &&
      source.split("/").every((part) => part && part !== "." && part !== "..") &&
      extensions.has(extname(source)), "Invalid original TypeScript source path");
    const raw = readSource(source);
    assert.ok(Buffer.isBuffer(raw), "Read original bytes as a Buffer");
    const sha256 = digest(raw);
    manifest.update(`${JSON.stringify(source)}\t${sha256}\n`);
    return { source, bytes: raw.length, sha256 };
  });
  assert.equal(manifest.digest("hex"), pin, "Source inventory differs from its registered digest");
  return inventory;
}

function summarizeOutcome(outcome) {
  const diagnostics = outcome.diagnostics.slice(0, 3).map(({ code, start, end, message }) =>
    ({ code, start, end, message: message.slice(0, 512) }));
  return { status: outcome.status, diagnosticCount: outcome.diagnostics.length, diagnostics };
}

const hasFields = (value, fields) => value && typeof value === "object" &&
  Object.keys(value).length === fields.length && fields.every((field) => Object.hasOwn(value, field));

function validMemberRow(row, byteLength, facet) {
  const offset = (value) => Number.isSafeInteger(value) && value >= 0 && value <= byteLength;
  const span = (value) => Array.isArray(value) && value.length === 2 &&
    value.every(offset) && value[0] <= value[1];
  if (!hasFields(row, ["owner", "index", "span", "key", ...facet.extra]) ||
      !offset(row.owner) || !Number.isSafeInteger(row.index) || row.index < 0 || !span(row.span)) return false;
  const key = hasFields(row.key, ["kind", "span", "raw"]) && facet.keys.has(row.key.kind) &&
    span(row.key.span) && typeof row.key.raw === "string";
  if (facet.name === "enums") return key && (row.initializerSpan === null || span(row.initializerSpan));
  return (key || row.key === null) && facet.kinds.has(row.kind) &&
    typeof row.optional === "boolean" && typeof row.readonly === "boolean" &&
    (row.typeSpan === null || span(row.typeSpan));
}

function malformed(message, field) {
  return { status: "native_error", diagnostics: [{ message }], ...(field ? { [field]: [] } : {}) };
}

function observeNative(probe, field, project) {
  try {
    return project();
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    return malformed(message.replaceAll(probe, "<probe>"), field);
  }
}

function projectNativeAdmission(probe, filename, raw, execute) {
  const run = execute(probe, ["--entities", "--stdin", filename], {
    input: raw, encoding: "utf8", timeout: 30_000, maxBuffer: 32 * 1024 * 1024,
  });
  const projection = classifyNativeRun(run);
  if (projection.status === "native_error") {
    return malformed(projection.reason.replaceAll(probe, "<probe>"));
  }
  return { status: projection.status, diagnostics: run.stderr ? [{ message: run.stderr.trim() }] : [] };
}

/** Run the actual Oxc-backed parser admission and both native member projections. */
export function projectNativeMemberCandidate(probe, filename, raw, execute = spawnSync) {
  const runMode = (binary, args, options) => {
    const result = execute(binary, args, options);
    if (result.status !== 0 && /^\s*(?:javascript-probe:\s*)?usage:/iu.test(result.stderr ?? "")) {
      throw new Error(`Native probe does not support ${args[0]}`);
    }
    return result;
  };
  return {
    admission: observeNative(probe, undefined, () => projectNativeAdmission(probe, filename, raw, runMode)),
    interfaces: observeNative(probe, "interfaceMembers", () => projectNativeInterfaceMembers(probe, filename, raw, runMode)),
    enums: observeNative(probe, "enumMembers", () => projectNativeEnumMembers(probe, filename, raw, runMode)),
  };
}

function validDiagnostics(outcome) {
  return Array.isArray(outcome?.diagnostics) &&
    outcome.diagnostics.every((diagnostic) => typeof diagnostic?.message === "string") &&
    (outcome.status === "accepted" ? !outcome.diagnostics.length : !!outcome.diagnostics.length);
}

function validateNativeAdmission(outcome) {
  if (!["accepted", "source_refused", "native_error"].includes(outcome?.status) || !validDiagnostics(outcome)) {
    return malformed("Invalid native parser admission result");
  }
  return outcome;
}

function validateNativeFacet(outcome, facet, byteLength) {
  const records = outcome?.[facet.field];
  const validStatus = outcome?.status === "native_error" || nativeFacetStatuses.has(outcome?.status);
  if (!validStatus || !validDiagnostics(outcome) || !Array.isArray(records) ||
    (outcome.status !== "accepted" ? records.length : !records.every((row) => validMemberRow(row, byteLength, facet)))) {
    return malformed(`Invalid native ${facet.name} projection result`, facet.field);
  }
  return outcome;
}

/** Require a known, successful record from both probe modes before scanning a corpus. */
export function preflightNativeMemberCandidate(projectReference, projectCandidate) {
  const source = "fdu-member-preflight.ts";
  const raw = Buffer.from("interface I { item: string; }\nenum E { Value = 1 }\n");
  const reference = projectReference(source, raw);
  assert.equal(reference.admission.status, "accepted", "Compiler rejected the TypeScript member preflight");
  const candidate = projectCandidate(source, raw);
  const admission = validateNativeAdmission(candidate?.admission);
  assert.equal(admission.status, "accepted",
    `Native parser preflight failed: ${admission.diagnostics[0]?.message.slice(0, 512)}`);
  for (const facet of facets) {
    const expected = reference[facet.name][facet.field];
    assert.equal(expected.length, 1, `Compiler preflight must yield one ${facet.name} record`);
    const observed = validateNativeFacet(candidate?.[facet.name], facet, raw.length);
    assert.equal(observed.status, "accepted",
      `Native ${facet.name} preflight failed: ${observed.diagnostics[0]?.message.slice(0, 512)}`);
    assert.ok(isDeepStrictEqual(observed[facet.field], expected),
      `Native ${facet.name} preflight did not produce the known member record`);
  }
}

function compareAdmission(reference, candidate) {
  const accepted = reference.status === "accepted" && candidate.status === "accepted";
  const refused = reference.status === "syntax_rejected" && candidate.status === "source_refused";
  const result = candidate.status === "native_error" ? "native_error"
    : accepted ? "exact" : refused ? "agreed_refusal" : "disagreement";
  return { result, reference: summarizeOutcome(reference), candidate: summarizeOutcome(candidate) };
}

function rowSample(row) {
  if (row === undefined) return null;
  const json = canonicalJson(row);
  return json.length <= 2048 ? { record: row } : { sha256: digest(json), preview: json.slice(0, 2048) };
}

function compareFacet(reference, candidate, field) {
  const expected = reference[field], observed = candidate[field];
  const result = {
    reference: { ...summarizeOutcome(reference), records: expected.length, recordsSha256: digest(canonicalJson(expected)) },
    candidate: { ...summarizeOutcome(candidate), records: observed.length, recordsSha256: digest(canonicalJson(observed)) },
  };
  if (candidate.status === "native_error") {
    result.result = "native_error";
  } else if (reference.status === "accepted" && candidate.status === "accepted") {
    let index = 0;
    while (index < Math.min(expected.length, observed.length) && isDeepStrictEqual(expected[index], observed[index])) {
      index++;
    }
    if (index === expected.length && index === observed.length) {
      result.result = "exact";
    } else {
      result.result = "disagreement";
      result.firstDifferentRecord = { index, reference: rowSample(expected[index]), candidate: rowSample(observed[index]) };
    }
  } else if (reference.status === candidate.status ||
      (reference.status === "syntax_rejected" && candidate.status === "native_rejected")) {
    result.result = "withheld";
  } else {
    result.result = "disagreement";
  }
  return result;
}

function countOutcomes(outcomes, categories = []) {
  const counts = new Map(categories.map((category) => [category, 0]));
  for (const outcome of outcomes) counts.set(outcome, (counts.get(outcome) ?? 0) + 1);
  return Object.fromEntries(counts);
}

function summarizeFacet(files, name) {
  const outcomes = files.map((file) => file[name]);
  const observations = (side) => outcomes.map((outcome) => outcome[side]);
  const summarizeSide = (side) => ({
    statuses: countOutcomes(observations(side).map(({ status }) => status)),
    acceptedZeroFiles: observations(side).filter(({ status, records }) => status === "accepted" && records === 0).length,
    acceptedRecords: observations(side).reduce((sum, { records }) => sum + records, 0),
  });
  return { results: countOutcomes(outcomes.map(({ result }) => result), comparisonResults),
    reference: summarizeSide("reference"), candidate: summarizeSide("candidate") };
}

/** Compare complete ordered records after pinning the original inventory and its bytes. */
export function compareCompilerProfileCorpus({ paths, pin, readSource, projectReference, projectCandidate }) {
  const inventory = pinInventory(paths, pin, readSource);
  let profile;
  const files = inventory.map((file) => {
    const { source, bytes, sha256 } = file;
    const raw = readSource(source);
    assert.ok(Buffer.isBuffer(raw) && raw.length === bytes && digest(raw) === sha256, `Original bytes changed: ${source}`);
    const reference = projectReference(source, raw);
    profile ??= reference.profile;
    assert.ok(profile && profile === reference.profile, "Compiler profile changed during comparison");
    const candidate = projectCandidate(source, raw);
    const admission = compareAdmission(reference.admission, validateNativeAdmission(candidate?.admission));
    const compared = Object.fromEntries(facets.map((facet) => [facet.name, compareFacet(
      reference[facet.name], validateNativeFacet(candidate?.[facet.name], facet, bytes), facet.field)]));
    const outcomes = [admission.result, ...Object.values(compared).map(({ result }) => result)];
    const result = outcomes.includes("native_error") ? "native_error"
      : outcomes.includes("disagreement") ? "disagreement" : outcomes.every((outcome) => outcome === "exact") ? "exact" : "withheld";
    return { ...file, result, admission, ...compared };
  });
  return {
    schema: 1, scope: "pinned-original-typescript-member-comparison", profile, sourceManifestSha256: pin,
    summary: { declaredFiles: inventory.length, results: countOutcomes(files.map(({ result }) => result), comparisonResults),
      admission: countOutcomes(files.map(({ admission }) => admission.result), admissionResults),
      interfaces: summarizeFacet(files, "interfaces"), enums: summarizeFacet(files, "enums") },
    files,
  };
}

function main() {
  const [typescriptDir, probePath, sourceRoot, pin, output, flag, ...extra] = process.argv.slice(2);
  assert.ok(typescriptDir && probePath && sourceRoot && pin && output &&
    (!flag || flag === "--require-exact") && !extra.length,
  "Usage: node compare_typescript_compiler_profile_corpus.mjs TYPESCRIPT_DIR PROBE CORPUS_ROOT MANIFEST_SHA256 OUTPUT [--require-exact]");
  const root = realpathSync(sourceRoot);
  const probe = realpathSync(probePath);
  const destination = resolve(realpathSync(dirname(output)), basename(output));
  assert.ok(!inside(root, destination) && destination !== probe &&
    !lstatSync(destination, { throwIfNoEntry: false })?.isSymbolicLink(),
  "Write comparison evidence separately from the corpus and probe");
  const executableSha256 = digest(readFileSync(probe));
  const ts = loadTypeScript(typescriptDir);
  const projectReference = (source, raw) => projectCompilerProfileMembers(ts, source, raw);
  const projectCandidate = (source, raw) => projectNativeMemberCandidate(probe, source, raw);
  preflightNativeMemberCandidate(projectReference, projectCandidate);
  const report = compareCompilerProfileCorpus({
    paths: sourceFiles(root), pin,
    readSource(source) {
      const path = resolve(root, source);
      assert.ok(inside(root, path) && realpathSync(path) === path, `Unexpected source path: ${source}`);
      return readFileSync(path);
    },
    projectReference, projectCandidate,
  });
  assert.equal(digest(readFileSync(probe)), executableSha256, "Probe changed during comparison");
  report.oracle = { name: "typescript", version: ts.version };
  report.candidate = { name: "javascript-probe", oxcVersion: "0.159.0", executableSha256 };
  writeFileAtomicSync(destination, JSON.stringify(report, null, 2) + "\n");
  console.log(JSON.stringify(report.summary));
  if (report.summary.results.native_error ||
    (flag === "--require-exact" && report.summary.results.exact !== report.summary.declaredFiles)) process.exitCode = 1;
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  try { main(); } catch (error) { console.error(error.message); process.exitCode = 1; }
}
