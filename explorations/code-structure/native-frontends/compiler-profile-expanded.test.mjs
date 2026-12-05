import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import test from "node:test";
import { loadTypeScript, projectEntities } from "../collect_typescript_declaration_oracle.mjs";
import { sourceFiles } from "../compare_typescript_alias_references.mjs";
import { pinInventory } from "../compare_typescript_compiler_profile_corpus.mjs";
import { summarizeEntityComparison } from "./compiler-profile-entities.mjs";
import {
  packageRegistration, registeredNeighborInputs, summarizeProjection, verifyExpandedReceipt,
} from "./compiler-profile-expanded.mjs";
import { neighborRegistration } from "./typescript-syntax-neighbors.mjs";

const packageRoot = process.env.TYPESCRIPT_DIR;
const ts = loadTypeScript(packageRoot);

test("the published TypeScript package inventory is complete and byte-pinned", () => {
  const readSource = (source) => readFileSync(resolve(packageRoot, source));
  const files = pinInventory(sourceFiles(packageRoot), packageRegistration.sourceManifestSha256, readSource);
  assert.deepEqual(files, packageRegistration.files);
  assert.equal(files.reduce((total, file) => total + file.bytes, 0), 3_730_785);
  assert.equal(files.filter(({ source }) => /^lib\/lib.*\.d\.ts$/u.test(source)).length, 100);
  assert.ok(files.some(({ source }) => source === "lib/typescript.d.ts"));
  assert.ok(files.some(({ source }) => source === "lib/tsserverlibrary.d.ts"));
  const oracle = files.map(({ source }) => ({ oracle: projectEntities(ts, source, readSource(source)) }));
  assert.deepEqual(summarizeProjection(oracle, "oracle"), packageRegistration.oracle);
});

test("neighboring syntax spans real contexts with complete compiler facts or a clean refusal", () => {
  const fixtures = registeredNeighborInputs();
  const observations = new Map(fixtures.map(({ id, filename, raw }) => [id, projectEntities(ts, filename, raw)]));
  assert.equal(fixtures.length, 170);
  assert.equal(fixtures.filter(({ raw }) => raw.subarray(0, 3).equals(Buffer.from("\ufeff"))).length, 68);
  assert.equal(fixtures.filter(({ raw }) => raw.includes("\r\n")).length, 68);
  assert.equal(fixtures.filter(({ raw }) => raw.includes("export {};\r\n")).length, 34);
  assert.deepEqual(summarizeProjection(Array.from(observations.values(), (oracle) => ({ oracle })), "oracle"),
    neighborRegistration.oracle);
  const controls = [
    ["constructor/escaped-getter", "accepted"],
    ["constructor/static-escaped-async-generator", "accepted"],
    ["constructor/bare-escaped", "native_rejected"],
    ["binding/array-pattern", "accepted"],
    ["binding/unrelated-initializer-error", "native_rejected"],
    ["index/escaped-await-interface", "accepted"],
    ["index/unrelated-member-type-error", "native_rejected"],
    ["combined/index-const-and-escaped-constructor", "native_rejected"],
  ];
  for (const [id, status] of controls) {
    const { entities, status: actual } = observations.get(id + "/explicit-bom-crlf");
    assert.equal(actual, status, id);
    if (status === "accepted") {
      assert.ok(entities.some(({ name }) => name === "Prior"));
      assert.ok(entities.some(({ name }) => name === "After"));
    } else {
      assert.deepEqual(entities, []);
    }
  }
});

test("discovery preserves discrepancies and rejects damaged inputs or operational failures", () => {
  const files = registeredNeighborInputs().map(({ id, filename, source, raw, sha256 }) => {
    const oracle = projectEntities(ts, filename, raw);
    const admitted = oracle.status === "accepted";
    return {
      id, source: filename, sourceText: source, bytes: raw.length, sha256,
      status: admitted ? "exact" : "agreed_refusal",
      oracle,
      candidate: {
        status: admitted ? "accepted" : "source_refused",
        diagnostics: admitted ? "" : "Syntax diagnostic",
        entities: structuredClone(oracle.entities),
      },
    };
  });
  files[0].status = "disagreement";
  files[0].candidate = { status: "source_refused", diagnostics: "Extra refusal", entities: [] };
  const executableSha256 = "a".repeat(64);
  const report = {
    schema: 1, cohort: "neighbors", identity: { fixtureManifestSha256: neighborRegistration.fixtureManifestSha256 },
    profile: "typescript-5.9.3-syntactic/1", projection: "js-ts-authored-entities-v1",
    oracle: { name: "typescript", version: "5.9.3" },
    candidate: { name: "swc-next", version: "0.7.0", mode: "--swc-compiler-profile-entities --stdin", executableSha256 },
    exact: false, summary: summarizeEntityComparison(files),
    referenceSummary: summarizeProjection(files, "oracle"),
    candidateSummary: summarizeProjection(files, "candidate"),
    files,
  };
  assert.equal(report.summary.disagreement, 1);
  verifyExpandedReceipt(report, "neighbors", executableSha256);
  const alteredRecord = structuredClone(report);
  const entity = alteredRecord.files.find((file) => file.status === "exact").candidate.entities[0];
  entity.name += "Changed";
  assert.throws(() => verifyExpandedReceipt(alteredRecord, "neighbors", executableSha256),
    /status differs from original outcomes/u);
  const hiddenError = structuredClone(report);
  const changedFile = hiddenError.files.find((file) => file.status === "exact");
  changedFile.candidate = { status: "native_error", diagnostics: "", reason: "timeout", entities: [] };
  hiddenError.candidateSummary = summarizeProjection(hiddenError.files, "candidate");
  assert.throws(() => verifyExpandedReceipt(hiddenError, "neighbors", executableSha256),
    /status differs from original outcomes/u);
  const partialRefusal = structuredClone(report);
  const declared = partialRefusal.files.find((file) => file.status === "exact").candidate.entities;
  partialRefusal.files.find((file) => file.status === "agreed_refusal").candidate.entities = declared;
  assert.throws(() => verifyExpandedReceipt(partialRefusal, "neighbors", executableSha256),
    /invalid candidate outcome/u);
  const altered = structuredClone(report);
  altered.files[0].sourceText += " ";
  assert.throws(() => verifyExpandedReceipt(altered, "neighbors", executableSha256));
  assert.throws(() => verifyExpandedReceipt(report, "neighbors", "b".repeat(64)));
  files[0].status = "native_error";
  files[0].candidate = { status: "native_error", diagnostics: "", reason: "timeout", entities: [] };
  report.summary = summarizeEntityComparison(files);
  report.candidateSummary = summarizeProjection(files, "candidate");
  assert.throws(() => verifyExpandedReceipt(report, "neighbors", executableSha256), /process or output failures/u);
});
