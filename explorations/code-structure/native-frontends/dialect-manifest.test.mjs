import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { requireDialectWitness, validateDialectManifest } from "./dialect-manifest.mjs";

const manifest = JSON.parse(readFileSync(new URL("dialect-corpora.json", import.meta.url), "utf8"));

test("the pinned manifest admits the required dialect and computed-member cohorts", () => {
  validateDialectManifest(manifest);
});

test("computed member cohorts require the two pinned whole-file paths", () => {
  for (const [index, cohort] of manifest.cohorts.entries()) {
    if (cohort.witness !== "computed_members") continue;
    const substitutedFile = structuredClone(manifest);
    substitutedFile.cohorts[index].files[0].path = `other.${cohort.language === "javascript" ? "js" : "ts"}`;
    assert.throws(() => validateDialectManifest(substitutedFile), /wrong required whole file/u);
  }
});

test("the VS Code witness requires independently counted parameter properties", () => {
  const missingWitness = structuredClone(manifest);
  const cohort = missingWitness.cohorts.find(({ name }) => name === "vscode-computed-members");
  delete cohort.additionalWitnesses;
  assert.throws(() => validateDialectManifest(missingWitness), /wrong additional coverage markers/u);
  assert.throws(() => requireDialectWitness(cohort, 0, "parameter_properties"), /missing parameter_properties syntax witness/u);
  cohort.additionalWitnesses = { parameter_properties: 3 };
  assert.throws(() => requireDialectWitness(cohort, 2, "parameter_properties"), /wrong parameter_properties count/u);
  requireDialectWitness(cohort, 3, "parameter_properties");
});

test("an empty manifest or missing required cohort cannot pass", () => {
  assert.throws(() => validateDialectManifest({ schema: 1, cohorts: [] }), /Missing required dialect cohort/u);
  for (const cohort of manifest.cohorts) {
    const reduced = { schema: 1, cohorts: manifest.cohorts.filter(({ name }) => name !== cohort.name) };
    assert.throws(() => validateDialectManifest(reduced), { message: `Missing required dialect cohort: ${cohort.name}` });
  }
});

test("each cohort requires its own marker, dialect files, and positive syntax witness", () => {
  for (const [index, cohort] of manifest.cohorts.entries()) {
    const missingMarker = structuredClone(manifest);
    delete missingMarker.cohorts[index].witness;
    assert.throws(() => validateDialectManifest(missingMarker), /required \w+ coverage marker/u);

    const missingFiles = structuredClone(manifest);
    missingFiles.cohorts[index].files = [];
    assert.throws(() => validateDialectManifest(missingFiles), /required nonempty source inventory/u);

    const wrongDialect = structuredClone(manifest);
    wrongDialect.cohorts[index].files[0].path = "untagged.txt";
    assert.throws(() => validateDialectManifest(wrongDialect), /outside the \..+ dialect/u);

    assert.throws(() => requireDialectWitness(cohort, 0), { message: `${cohort.name}: missing ${cohort.witness} syntax witness` });
    requireDialectWitness(cohort, 1);
  }
});

test("duplicate cohort names and duplicate source paths fail validation", () => {
  const duplicateCohort = structuredClone(manifest);
  duplicateCohort.cohorts.push(duplicateCohort.cohorts[0]);
  assert.throws(() => validateDialectManifest(duplicateCohort), /Duplicate dialect cohort: preact-jsx/u);

  const duplicateFile = structuredClone(manifest);
  duplicateFile.cohorts[0].files.push(duplicateFile.cohorts[0].files[0]);
  assert.throws(() => validateDialectManifest(duplicateFile), /duplicate source path/u);
});
