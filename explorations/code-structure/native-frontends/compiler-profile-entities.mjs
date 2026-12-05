// Compare admission and complete authored-entity rows under the compiler profile.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { lstatSync, readFileSync, realpathSync } from "node:fs";
import { basename, dirname, resolve, sep } from "node:path";
import { isDeepStrictEqual } from "node:util";
import { writeFileAtomicSync } from "../../../scripts/atomic-write.mjs";
import { loadTypeScript, projectEntities } from "../collect_typescript_declaration_oracle.mjs";
import { sourceFiles } from "../compare_typescript_alias_references.mjs";
import { pinInventory } from "../compare_typescript_compiler_profile_corpus.mjs";
import { syntaxContextFixtures } from "../fixtures/typescript-syntax-contexts.mjs";
import { classifyNativeRun } from "./entity-pair.mjs";
import { difference } from "./record-comparison.mjs";

export const mode = "--swc-compiler-profile-entities";
export const profile = "typescript-5.9.3-syntactic/1";
export const projection = "js-ts-authored-entities-v1";
const digest = (bytes) => createHash("sha256").update(bytes).digest("hex");
const cohortCounts = new Map([
  ["typescript-contexts", { exact: 225, agreed_refusal: 140 }],
  ["tbd-typescript", { exact: 391, agreed_refusal: 0 }],
  ["radix-tsx", { exact: 6, agreed_refusal: 0 }],
  ["typescript-enums", { exact: 2, agreed_refusal: 0 }],
  ["vscode-computed-members", { exact: 1, agreed_refusal: 0 }],
  ["typescript-alias-import-types", { exact: 3, agreed_refusal: 0 }],
  ["typescript-es5", { exact: 1, agreed_refusal: 0 }],
]);

export function compareEntitySource(ts, probe, filename, raw, execute = spawnSync) {
  const oracle = projectEntities(ts, filename, raw);
  const run = execute(probe, [mode, "--stdin", filename], {
    input: raw, encoding: "utf8", timeout: 30_000, maxBuffer: 4 * 1024 * 1024,
  });
  const outcome = classifyNativeRun(run);
  const candidate = {
    ...outcome,
    diagnostics: run.stderr?.trim() ?? "",
    entities: outcome.entities ?? [],
  };
  if (candidate.status === "native_error") return { status: "native_error", oracle, candidate };
  if (oracle.status === "native_rejected" && candidate.status === "source_refused") {
    return { status: "agreed_refusal", oracle, candidate };
  }
  if (oracle.status !== "accepted" || candidate.status !== "accepted") {
    return { status: "disagreement", oracle, candidate };
  }
  if (isDeepStrictEqual(candidate.entities, oracle.entities)) {
    return { status: "exact", oracle, candidate };
  }
  return {
    status: "disagreement", oracle, candidate,
    difference: difference(oracle.entities, candidate.entities, Infinity, true),
  };
}

export function compareOriginals(ts, probe, root, pin, expectedFiles) {
  function readSource(source) {
    const path = resolve(root, source);
    assert.ok(path.startsWith(root + sep) && realpathSync(path) === path, "Unexpected original source path");
    return readFileSync(path);
  }

  const files = pinInventory(sourceFiles(root), pin, readSource);
  if (expectedFiles) assert.deepEqual(files, expectedFiles, "Original paths, sizes or digests differ");
  return files.map((file) => {
    const raw = readSource(file.source);
    assert.ok(raw.length === file.bytes && digest(raw) === file.sha256, "Original source changed during comparison");
    return { ...file, ...compareEntitySource(ts, probe, file.source, raw) };
  });
}

function compareContexts(ts, probe) {
  return syntaxContextFixtures().map(({ id, family, filename, source }) => {
    const raw = Buffer.from(source);
    return {
      id, family, source: filename, bytes: raw.length, sha256: digest(raw),
      ...compareEntitySource(ts, probe, filename, raw),
    };
  });
}

export function summarizeEntityComparison(files) {
  const counts = { exact: 0, agreed_refusal: 0, disagreement: 0, native_error: 0 };
  let entities = 0, acceptedZeroFiles = 0;
  for (const { status, oracle } of files) {
    counts[status]++;
    if (status === "exact") {
      entities += oracle.entities.length;
      acceptedZeroFiles += Number(oracle.entities.length === 0);
    }
  }
  return { files: files.length, ...counts, entities, acceptedZeroFiles };
}

export function checkEntityReceipts(readReceipt, executableSha256) {
  assert.match(executableSha256, /^[a-f0-9]{64}$/u, "Missing candidate build digest");
  const failures = [];
  for (const [cohort, { exact, agreed_refusal }] of cohortCounts) {
    try {
      const report = readReceipt(cohort);
      const { summary } = report;
      assert.ok(report.profile === profile && report.projection === projection &&
        report.candidate.mode === mode + " --stdin" &&
        report.candidate.executableSha256 === executableSha256, "Wrong profile, projection, or probe");
      assert.ok(summary.files === exact + agreed_refusal && summary.exact === exact &&
        summary.agreed_refusal === agreed_refusal && summary.disagreement === 0 &&
        summary.native_error === 0, "Admission or ordered entity records differ");
      assert.deepEqual(summary, summarizeEntityComparison(report.files), "Summary differs from file results");
    } catch (error) {
      failures.push(cohort + ": " + error.message);
    }
  }
  return failures;
}

function main() {
  if (process.argv[2] === "check") {
    const [results, ...extra] = process.argv.slice(3);
    assert.ok(results && !extra.length, "Usage: node compiler-profile-entities.mjs check RESULTS_DIR");
    const readJson = (name) => JSON.parse(readFileSync(resolve(results, name), "utf8"));
    const build = readJson("native-javascript-build.json");
    const failures = checkEntityReceipts(
      (cohort) => readJson(cohort + "-swc-compiler-profile-entities.json"), build.executable?.sha256,
    );
    if (failures.length) {
      for (const failure of failures) console.error(failure);
      process.exitCode = 1;
    }
    return;
  }
  const [input, typescriptDir, probePath, output, corpusRoot, pin, ...extra] = process.argv.slice(2);
  const contexts = input === "contexts";
  assert.ok(typescriptDir && probePath && output && !extra.length &&
    (contexts ? !corpusRoot && !pin : input === "originals" && corpusRoot && pin),
  "Usage: node compiler-profile-entities.mjs contexts TYPESCRIPT_DIR PROBE OUTPUT | originals TYPESCRIPT_DIR PROBE OUTPUT CORPUS_ROOT MANIFEST_SHA256");
  const probe = realpathSync(probePath);
  const root = contexts ? undefined : realpathSync(corpusRoot);
  const destination = resolve(realpathSync(dirname(output)), basename(output));
  assert.ok(destination !== probe && (!root || !destination.startsWith(root + sep)) &&
    !lstatSync(destination, { throwIfNoEntry: false })?.isSymbolicLink(),
  "Write comparison evidence separately from the corpus and probe");

  const executableSha256 = digest(readFileSync(probe));
  const ts = loadTypeScript(typescriptDir);
  const files = contexts ? compareContexts(ts, probe) : compareOriginals(ts, probe, root, pin);
  assert.equal(digest(readFileSync(probe)), executableSha256, "Probe changed during qualification");
  const summary = summarizeEntityComparison(files);
  const report = {
    schema: 1,
    profile, projection,
    ...(contexts ? { fixtureSet: "contexts" } : { sourceManifestSha256: pin }),
    oracle: { name: "typescript", version: ts.version },
    candidate: { name: "swc-next", version: "0.7.0", mode: mode + " --stdin", executableSha256 },
    summary, files,
  };
  writeFileAtomicSync(destination, JSON.stringify(report, null, 2) + "\n");
  console.log(JSON.stringify(summary));
}

if (import.meta.main) {
  try { main(); } catch (error) { console.error(error.message); process.exitCode = 1; }
}
