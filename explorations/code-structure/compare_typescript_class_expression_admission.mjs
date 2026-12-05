// Compiler admission is normative; Oxc remains a separately pinned observation audit.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { isDeepStrictEqual } from "node:util";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import { acceptsClassExpressionSource, classExpressionProfile, classExpressionSelectors } from "./collect_typescript_class_expression_members_oracle.mjs";
import { originalsAt, projectSource } from "./compare_typescript_class_expression_members.mjs";
import { fingerprintAuditObservation } from "./audit_typescript_class_expression_members.mjs";

export const admissionRegistry = JSON.parse(readFileSync(new URL("./native-frontends/typescript-class-expression-admission-corpus.json", import.meta.url)));
const sha256 = (raw) => createHash("sha256").update(raw).digest("hex");
const identity = ({ path, bytes, sha256, gitBlobSha1 }) => ({ path, bytes, sha256, gitBlobSha1 });
export const compilerFingerprint = ({ reference, native }) => fingerprintAuditObservation({ reference, second: null, native });
export const oxcFingerprint = ({ second }) => fingerprintAuditObservation({ reference: null, second, native: null });

export function compareCompilerProjections(reference, native) {
  if (reference?.status === "source_refused" && Array.isArray(reference.diagnostics) && reference.diagnostics.length
    && typeof native?.stderr === "string" && native.stderr.trim()
    && isDeepStrictEqual(native, { status: "source_refused", stderr: native.stderr })) return "source_refused";
  if (reference?.status !== "projected" || !isDeepStrictEqual(reference, native)) return "disagreement";
  return reference.census.otherMembers === 0 ? "exact" : "unprojected_members";
}

export function assessCompilerAdmission(cohort, files) {
  const mismatches = [], oxcMismatches = [];
  if (!isDeepStrictEqual(files.map(identity), cohort.files.map(identity))) mismatches.push("original identities");
  const summary = { files: files.length, exactFiles: 0, refusedFiles: 0, zeroExpressionFiles: 0,
    expressions: 0, named: 0, members: 0, computedMembers: 0, staticMembers: 0,
    staticBlocks: 0, otherMembers: 0, zeroMemberExpressions: 0 };
  const oxcSummary = { projected: 0, source_refused: 0, frontend_error: 0 };
  for (const file of files) {
    const expected = cohort.files.find(({ path }) => path === file.path);
    const status = compareCompilerProjections(file.reference, file.native);
    if (!expected || file.status !== status || status !== expected.status
      || compilerFingerprint(file) !== expected.compilerObservationSha256) mismatches.push(file.path);
    if (!expected || file.second?.status !== expected.oxcStatus
      || oxcFingerprint(file) !== expected.oxcObservationSha256) oxcMismatches.push(file.path);
    if (Object.hasOwn(oxcSummary, file.second?.status)) oxcSummary[file.second.status]++;
    if (status === "source_refused") summary.refusedFiles++;
    if (status === "exact") {
      summary.exactFiles++;
      summary.zeroExpressionFiles += Number(file.reference.expressions.length === 0);
      for (const [key, count] of Object.entries(file.reference.census)) summary[key] += count;
    }
  }
  if (!isDeepStrictEqual(summary, cohort.expectedSummary)) mismatches.push("summary");
  if (!isDeepStrictEqual(oxcSummary, cohort.expectedOxcSummary)) oxcMismatches.push("summary");
  return { status: mismatches.length || oxcMismatches.length ? "disagreement" : "qualified",
    compilerStatus: mismatches.length ? "disagreement" : "exact",
    oxcAuditStatus: oxcMismatches.length ? "audit_changed" : "audit_matched",
    summary, oxcSummary, mismatches, oxcMismatches };
}

export function compareAdmissionOriginals(ts, oxc, candidate, cohortName, originals) {
  const cohort = admissionRegistry.cohorts.find(({ name }) => name === cohortName);
  assert.ok(cohort, "Unknown frozen compiler-admission cohort");
  const sorted = [...originals].sort((a, b) => a.path < b.path ? -1 : a.path > b.path ? 1 : 0);
  assert.ok(sorted.every(({ path }) => acceptsClassExpressionSource(path, cohort.selector)), "Original outside selected dialect");
  const identities = sorted.map(({ path, raw }) => ({ path, bytes: raw.length, sha256: sha256(raw),
    gitBlobSha1: createHash("sha1").update(`blob ${raw.length}\0`).update(raw).digest("hex") }));
  assert.deepEqual(identities, cohort.files.map(identity), "Original admission inventory differs");
  const sourceManifestSha256 = sha256(identities.map(({ path, sha256 }) => `${JSON.stringify(path)}\t${sha256}\n`).join(""));
  assert.equal(sourceManifestSha256, cohort.sourceManifestSha256, "Original admission manifest differs");
  assert.ok(candidate && candidate !== "-", "Compiler admission requires the native candidate");
  const nativeExecutableSha256 = sha256(readFileSync(candidate));
  const files = identities.map((id, i) => {
    const projections = projectSource(ts, oxc, candidate, id.path, sorted[i].raw, { selector: cohort.selector });
    return { ...id, status: compareCompilerProjections(projections.reference, projections.native), ...projections };
  });
  assert.equal(sha256(readFileSync(candidate)), nativeExecutableSha256, "Native executable changed during replay");
  return { schema: 1, projection: "typescript-tsx-class-expression-compiler-admission-v1",
    profile: classExpressionProfile, selector: cohort.selector, cohort: cohort.name, sourceCommit: cohort.commit,
    sourceManifestSha256, nativeExecutableSha256,
    frontends: { node: process.version, typescript: ts.version, oxc: "0.95.0", native: "swc-next-0.7.0" },
    scope: admissionRegistry.scope, ...assessCompilerAdmission(cohort, files), files };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [typescript, oxc, candidate, name, root, output, ...extra] = process.argv.slice(2);
  assert.ok(typescript && oxc && candidate && name && root && output && !extra.length,
    "Usage: node compare_typescript_class_expression_admission.mjs TYPESCRIPT_DIR OXC_DIR NATIVE_PROBE COHORT SOURCE_ROOT OUTPUT_JSON_OR_DASH");
  assert.equal(process.version, "v24.18.0");
  const cohort = admissionRegistry.cohorts.find(({ name: key }) => key === name);
  assert.ok(cohort, "Unknown frozen compiler-admission cohort");
  const report = compareAdmissionOriginals(loadTypeScript(typescript), await loadOxc(oxc), candidate, name,
    originalsAt(root, new Set(classExpressionSelectors[cohort.selector])));
  if (output === "-") console.log(JSON.stringify(report));
  else { writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n"); console.log(JSON.stringify({ cohort: name, status: report.status, ...report.summary, oxc: report.oxcSummary })); }
  if (report.status !== "qualified") process.exitCode = 1;
}
