// Retain every comparison on neighboring syntax and the published package types.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { lstatSync, readFileSync, realpathSync } from "node:fs";
import { resolve, sep } from "node:path";
import { writeFileAtomicSync } from "../../../scripts/atomic-write.mjs";
import { loadTypeScript } from "../collect_typescript_declaration_oracle.mjs";
import {
  compareEntitySource, compareOriginals, mode, profile, projection, summarizeEntityComparison, verifyEntityComparisons,
} from "./compiler-profile-entities.mjs";
import { neighborRegistration, syntaxNeighborFixtures } from "./typescript-syntax-neighbors.mjs";

const digest = (bytes) => createHash("sha256").update(bytes).digest("hex");
const readJson = (path) => JSON.parse(readFileSync(path, "utf8"));
export const packageRegistration = readJson(new URL("typescript-package-types.json", import.meta.url));
const registrations = new Map([
  ["neighbors", neighborRegistration],
  ["package-types", packageRegistration],
]);

export function registeredNeighborInputs() {
  const inventory = createHash("sha256");
  const fixtures = syntaxNeighborFixtures().map(({ id, family, context, filename, source }) => {
    const raw = Buffer.from(source);
    const sha256 = digest(raw);
    inventory.update(JSON.stringify([id, filename]) + "\t" + sha256 + "\n");
    return { id, family, context, filename, source, sha256, raw };
  });
  assert.equal(fixtures.length, neighborRegistration.oracle.files, "Wrong neighbor denominator");
  assert.equal(new Set(fixtures.map(({ id }) => id)).size, fixtures.length, "Duplicate neighbor fixture ID");
  assert.equal(inventory.digest("hex"), neighborRegistration.fixtureManifestSha256,
    "Neighbor fixture bytes or source names changed");
  return fixtures;
}

export function summarizeProjection(files, arm) {
  const summary = { files: files.length, admitted: 0, refused: 0, entities: 0, acceptedZeroFiles: 0,
    byKind: { class: 0, enum: 0, function: 0, interface: 0, type_alias: 0 } };
  for (const file of files) {
    const { status, entities } = file[arm];
    if (status === "accepted") {
      summary.admitted++;
      summary.entities += entities.length;
      summary.acceptedZeroFiles += Number(entities.length === 0);
      for (const { kind } of entities) summary.byKind[kind]++;
    } else if (status === "native_rejected" || status === "source_refused") {
      summary.refused++;
    }
  }
  return summary;
}

function runNeighbors(ts, probe) {
  return registeredNeighborInputs().map(({ id, family, context, filename, source, sha256, raw }) => ({
    id, family, context, source: filename, sourceText: source, bytes: raw.length, sha256,
    ...compareEntitySource(ts, probe, filename, raw),
  }));
}

function runPackage(ts, probe, root) {
  const lock = readJson(new URL("references/package-lock.json", import.meta.url));
  const { version, integrity } = lock.packages["node_modules/typescript"];
  assert.equal(packageRegistration.schema, 1);
  assert.deepEqual(packageRegistration.package, { name: "typescript", version, integrity },
    "The package manifest does not match the pinned reference dependency");
  return compareOriginals(ts, probe, root, packageRegistration.sourceManifestSha256, packageRegistration.files);
}

const reportName = (cohort) => "typescript-" + cohort + "-swc-compiler-profile-entities.json";

function reportIdentity(cohort, registration) {
  return cohort === "neighbors"
    ? { fixtureManifestSha256: registration.fixtureManifestSha256 }
    : { sourceManifestSha256: registration.sourceManifestSha256, package: registration.package };
}

export function verifyExpandedReceipt(report, cohort, executableSha256) {
  const registration = registrations.get(cohort);
  assert.equal(report.schema, 1);
  assert.equal(report.cohort, cohort);
  assert.equal(report.profile, profile);
  assert.equal(report.projection, projection);
  assert.deepEqual(report.identity, reportIdentity(cohort, registration));
  assert.deepEqual(report.oracle, { name: "typescript", version: packageRegistration.package.version });
  assert.deepEqual(report.candidate, { name: "swc-next", version: "0.7.0", mode: mode + " --stdin", executableSha256 });
  if (cohort === "neighbors") {
    assert.deepEqual(report.files.map(({ id, source, bytes, sha256, sourceText }) =>
      ({ id, source, bytes, sha256, sourceText })),
    registeredNeighborInputs().map(({ id, filename, raw, sha256, source }) =>
      ({ id, source: filename, bytes: raw.length, sha256, sourceText: source })));
  } else {
    assert.deepEqual(report.files.map(({ source, bytes, sha256 }) => ({ source, bytes, sha256 })),
      registration.files);
  }
  verifyEntityComparisons(report.files);
  assert.deepEqual(report.summary, summarizeEntityComparison(report.files));
  assert.deepEqual(report.referenceSummary, summarizeProjection(report.files, "oracle"));
  assert.deepEqual(report.referenceSummary, registration.oracle);
  assert.deepEqual(report.candidateSummary, summarizeProjection(report.files, "candidate"));
  assert.equal(report.exact, report.summary.disagreement === 0 && report.summary.native_error === 0);
  // A parser disagreement belongs in this expanded discovery receipt.
  assert.equal(report.summary.native_error, 0, "Candidate process or output failures");
}

function main() {
  const [command, ...args] = process.argv.slice(2);
  if (command === "check") {
    const [directory] = args;
    assert.ok(directory && args.length === 1, "Usage: node compiler-profile-expanded.mjs check RESULTS_DIR");
    const { executable } = readJson(resolve(directory, "native-javascript-build.json"));
    assert.match(executable?.sha256, /^[a-f0-9]{64}$/u, "Missing candidate build digest");
    const failures = [];
    for (const cohort of registrations.keys()) {
      try {
        verifyExpandedReceipt(readJson(resolve(directory, reportName(cohort))), cohort, executable.sha256);
      } catch (error) {
        failures.push(cohort + ": " + error.message);
      }
    }
    if (failures.length) throw new Error(failures.join("\n"));
    return;
  }

  const [typescriptDir, probePath, resultsDir] = args;
  const registration = registrations.get(command);
  assert.ok(registration && typescriptDir && probePath && resultsDir && args.length === 3,
    "Usage: node compiler-profile-expanded.mjs neighbors|package-types TYPESCRIPT_DIR PROBE RESULTS_DIR");
  const root = realpathSync(typescriptDir);
  const probe = realpathSync(probePath);
  const output = resolve(realpathSync(resultsDir), reportName(command));
  assert.ok(!output.startsWith(root + sep) && output !== probe &&
    !lstatSync(output, { throwIfNoEntry: false })?.isSymbolicLink(),
  "Write evidence separately from the package and probe");
  const executableSha256 = digest(readFileSync(probe));
  const ts = loadTypeScript(root);
  const files = command === "neighbors" ? runNeighbors(ts, probe) : runPackage(ts, probe, root);
  assert.equal(digest(readFileSync(probe)), executableSha256, "Probe changed during qualification");
  const summary = summarizeEntityComparison(files);
  const report = {
    schema: 1, cohort: command, identity: reportIdentity(command, registration),
    profile, projection,
    oracle: { name: "typescript", version: ts.version },
    candidate: { name: "swc-next", version: "0.7.0", mode: mode + " --stdin", executableSha256 },
    exact: summary.disagreement === 0 && summary.native_error === 0,
    summary,
    referenceSummary: summarizeProjection(files, "oracle"),
    candidateSummary: summarizeProjection(files, "candidate"),
    files,
  };
  writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n");
  console.log(JSON.stringify({ cohort: report.cohort, exact: report.exact, ...report.summary }));
}

if (import.meta.main) {
  try { main(); } catch (error) { console.error(error.message); process.exitCode = 1; }
}
