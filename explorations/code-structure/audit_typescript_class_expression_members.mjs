// Retain the complete class-root population, including known admission differences.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { isDeepStrictEqual } from "node:util";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import { classExpressionProfile } from "./collect_typescript_class_expression_members_oracle.mjs";
import { compareProjections } from "./compare_javascript_class_expression_members.mjs";
import { originalsAt, projectSource } from "./compare_typescript_class_expression_members.mjs";

export const admissionAudit = JSON.parse(readFileSync(new URL("./native-frontends/typescript-class-root-audit.json", import.meta.url)));
const sha256 = (raw) => createHash("sha256").update(raw).digest("hex");
const identity = ({ path, bytes, sha256, gitBlobSha1 }) => ({ path, bytes, sha256, gitBlobSha1 });

/** Bind records and diagnostics to each pinned original, omitting Oxc display formatting. */
export function fingerprintAuditObservation({ reference, second, native }) {
  const oxc = Array.isArray(second?.diagnostics)
    ? { ...second, diagnostics: second.diagnostics.map((entry) => {
      if (!entry || typeof entry !== "object" || Array.isArray(entry)) return entry;
      const { codeframe, ...diagnostic } = entry;
      return diagnostic;
    }) }
    : second;
  const canonical = JSON.stringify({ reference, oxc, native }, (_, value) => {
    if (!value || typeof value !== "object" || Array.isArray(value)) return value;
    return Object.fromEntries(Object.keys(value).sort().map((key) => [key, value[key]]));
  });
  return sha256(canonical);
}

/** Compare actual frontend observations, never turn a known disagreement into exact. */
export function assessAdmissionAudit(files) {
  const mismatches = [];
  const expectedFiles = admissionAudit.files;
  if (!isDeepStrictEqual(files.map(identity), expectedFiles.map(identity))) mismatches.push("original identities");
  const summary = { files: files.length, exactFiles: 0, refusedFiles: 0, disagreementFiles: 0,
    zeroExpressionFiles: 0, expressions: 0, members: 0, referenceExpressions: 0, referenceMembers: 0 };
  for (const file of files) {
    const expected = expectedFiles.find(({ path }) => path === file.path);
    const { reference, second, native } = file;
    if (!reference || !second || !native || fingerprintAuditObservation(file) !== expected?.observationSha256) {
      mismatches.push(file.path);
      continue;
    }
    const result = compareProjections(reference, second, native);
    const observation = { status: result.status, typescript: reference.status, oxc: second.status,
      native: native?.status ?? null, census: reference.census ?? null };
    if (file.status !== result.status || !isDeepStrictEqual(observation, expected?.expected)
      || (expected?.expectedReference && !isDeepStrictEqual(reference, expected.expectedReference))) {
      mismatches.push(file.path);
    }
    if (result.status === "exact") {
      summary.exactFiles++;
      summary.zeroExpressionFiles += Number(result.expressions.length === 0);
      summary.expressions += result.census.expressions;
      summary.members += result.census.members;
    } else if (result.status === "source_refused") summary.refusedFiles++;
    else summary.disagreementFiles++;
    summary.referenceExpressions += reference.census?.expressions ?? 0;
    summary.referenceMembers += reference.census?.members ?? 0;
  }
  if (!isDeepStrictEqual(summary, admissionAudit.expectedSummary)) mismatches.push("summary");
  return { status: mismatches.length ? "audit_changed" : "audit_matched", summary, mismatches };
}

export function auditOriginals(ts, oxc, candidate, originals) {
  const sorted = [...originals].sort((a, b) => a.path < b.path ? -1 : a.path > b.path ? 1 : 0);
  const identities = sorted.map(({ path, raw }) => ({ path, bytes: raw.length, sha256: sha256(raw),
    gitBlobSha1: createHash("sha1").update(`blob ${raw.length}\0`).update(raw).digest("hex") }));
  assert.deepEqual(identities, admissionAudit.files.map(identity), "Original audit inventory differs");
  const sourceManifestSha256 = sha256(identities.map(({ path, sha256 }) => `${JSON.stringify(path)}\t${sha256}\n`).join(""));
  assert.equal(sourceManifestSha256, admissionAudit.sourceManifestSha256, "Original audit manifest differs");
  assert.ok(candidate && candidate !== "-", "The admission audit requires all three frontends");
  const nativeExecutableSha256 = sha256(readFileSync(candidate));
  const files = identities.map((identity, index) => {
    const projections = projectSource(ts, oxc, candidate, identity.path, sorted[index].raw);
    const { reference, second, native } = projections;
    return { ...identity, status: compareProjections(reference, second, native).status, ...projections };
  });
  assert.equal(sha256(readFileSync(candidate)), nativeExecutableSha256, "Native executable changed during audit");
  return {
    schema: 1, projection: "typescript-class-expression-members-admission-audit-v1", profile: classExpressionProfile,
    qualification: false, cohort: admissionAudit.name, sourceCommit: admissionAudit.commit,
    sourceManifestSha256, nativeExecutableSha256,
    frontends: { node: process.version, typescript: ts.version, oxc: "0.95.0", native: "swc-next-0.7.0" },
    scope: { population: admissionAudit.scope,
      counts: "expressions and members count the exact rows; referenceExpressions and referenceMembers include admitted compiler records from disagreement rows",
      gap: "awaitAndYieldInProperty.ts is compiler/native-exact and Oxc-refused; nestedClassDeclaration.ts remains jointly refused; the separate compiler-admission registry qualifies its finite TSX population" },
    expectedSummary: admissionAudit.expectedSummary, ...assessAdmissionAudit(files), files,
  };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [typescript, oxc, candidate, root, output, ...extra] = process.argv.slice(2);
  assert.ok(typescript && oxc && candidate && root && output && !extra.length,
    "Usage: node audit_typescript_class_expression_members.mjs TYPESCRIPT_DIR OXC_DIR NATIVE_PROBE SOURCE_ROOT OUTPUT_JSON_OR_DASH");
  assert.equal(process.version, "v24.18.0");
  const report = auditOriginals(loadTypeScript(typescript), await loadOxc(oxc), candidate, originalsAt(root));
  if (output === "-") console.log(JSON.stringify(report));
  else { writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n"); console.log(JSON.stringify(report.summary)); }
  if (report.status !== "audit_matched") process.exitCode = 1;
}
