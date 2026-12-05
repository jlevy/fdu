// Bind the SWC/Oxc comparison to an already qualified original file inventory.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { lstatSync, readFileSync, realpathSync } from "node:fs";
import { basename, dirname, extname, isAbsolute, relative, resolve, sep } from "node:path";
import { pathToFileURL } from "node:url";
import { writeFileAtomicSync } from "../../../scripts/atomic-write.mjs";
import { loadTypeScript } from "../collect_typescript_declaration_oracle.mjs";
import { compareSource } from "./entity-pair.mjs";

const extensions = new Map([
  ["javascript", new Set([".js", ".jsx", ".mjs", ".cjs"])],
  ["typescript", new Set([".ts", ".tsx", ".mts", ".cts"])],
]);
const digest = (raw) => createHash("sha256").update(raw).digest("hex");
const isDigest = (hash) => typeof hash === "string" && /^[0-9a-f]{64}$/.test(hash);

export function qualifiedFiles(receipt, manifestSha256, executableSha256, typescriptVersion) {
  assert.equal(receipt.schema, 1, "unrecognized original qualification schema");
  assert.ok(isDigest(manifestSha256), "registered source manifest SHA-256 required");
  assert.equal(receipt.sourceManifestSha256, manifestSha256, "original qualification has another inventory");
  assert.equal(receipt.candidate?.protocol, "source-bytes-stdin", "original qualification must use a native probe");
  assert.equal(receipt.candidate.executableSha256, executableSha256, "original qualification used another probe");
  const entities = receipt.authoredEntityComparison;
  assert.deepEqual(entities?.oracle, { name: "typescript", version: typescriptVersion });
  const { summary, cases } = receipt;
  assert.ok(Array.isArray(cases) && cases.length, "original qualification contains no source files");
  assert.equal(summary.files, cases.length, "incomplete original qualification");
  assert.equal(entities.summary.exactCompleteFiles, cases.length, "original entity qualification has unmatched files");
  const languageExtensions = extensions.get(receipt.language);
  assert.ok(languageExtensions, "unrecognized original language");
  const seen = new Set();
  const manifest = createHash("sha256");
  let records = 0;
  const files = cases.map(({ source, bytes, sha256, complete, authoredEntities }) => {
    assert.ok(typeof source === "string" && !source.includes("\\") && !source.includes("\0")
      && source.split("/").every((part) => part && part !== "." && part !== "..")
      && languageExtensions.has(extname(source)), "invalid original source path");
    assert.ok(!seen.has(source), `duplicate original source: ${source}`);
    seen.add(source);
    assert.ok(Number.isSafeInteger(bytes) && bytes >= 0 && isDigest(sha256),
      `invalid source identity: ${source}`);
    assert.ok(complete === true && authoredEntities
      && Number.isSafeInteger(authoredEntities.nativeFacts) && authoredEntities.nativeFacts >= 0
      && authoredEntities.matched === authoredEntities.nativeFacts
      && [authoredEntities.missing, authoredEntities.extra, authoredEntities.metadataDisagreements]
        .every((list) => Array.isArray(list) && list.length === 0)
      && authoredEntities.orderMismatch === false,
    `inexact original entity rows: ${source}`);
    manifest.update(`${JSON.stringify(source)}\t${sha256}\n`);
    records += authoredEntities.nativeFacts;
    return { source, bytes, sha256, expectedEntities: authoredEntities.nativeFacts };
  });
  assert.equal(manifest.digest("hex"), manifestSha256, "original qualification inventory changed");
  assert.equal(entities.summary.nativeFacts, records, "original entity count differs from source records");
  return files;
}

function inside(root, path) {
  const remainder = relative(root, path);
  return remainder !== ".." && !remainder.startsWith(`..${sep}`) && !isAbsolute(remainder);
}

function compareFile(ts, probe, root, file) {
  const path = resolve(root, file.source);
  assert.ok(inside(root, path) && realpathSync(path) === path, `unexpected source path: ${file.source}`);
  const raw = readFileSync(path);
  assert.ok(raw.length === file.bytes && digest(raw) === file.sha256, `original source changed: ${file.source}`);
  const result = compareSource(ts, probe, file.source, raw);
  if (result.status !== "exact") return { ...file, ...result, status: "disagreement" };
  if (result.entities.length !== file.expectedEntities) {
    return { ...file, ...result, status: "disagreement", reason: "entity count changed from original qualification" };
  }
  return { ...file, ...result };
}

function main() {
  const [typescriptDir, probePath, sourceRoot, receiptPath, manifestSha256, output] = process.argv.slice(2);
  assert.ok(output && process.argv.length === 8,
    "Usage: node entity-corpus.mjs TYPESCRIPT_DIR PROBE CORPUS_ROOT ORIGINAL_QUALIFICATION MANIFEST_SHA256 OUTPUT");
  const root = realpathSync(sourceRoot);
  const probe = realpathSync(probePath);
  const receiptFile = realpathSync(receiptPath);
  const destination = resolve(realpathSync(dirname(output)), basename(output));
  assert.ok(!inside(root, destination) && destination !== receiptFile && destination !== probe
    && !lstatSync(destination, { throwIfNoEntry: false })?.isSymbolicLink(),
    "write corpus evidence separately from the sources, probe, and original receipt");

  const ts = loadTypeScript(typescriptDir);
  const rawReceipt = readFileSync(receiptFile);
  const receipt = JSON.parse(rawReceipt);
  const executableSha256 = digest(readFileSync(probe));
  const inventory = qualifiedFiles(receipt, manifestSha256, executableSha256, ts.version);
  const files = inventory.map((file) => compareFile(ts, probe, root, file));
  assert.equal(digest(readFileSync(probe)), executableSha256, "probe changed during qualification");
  const exact = files.filter(({ status }) => status === "exact");
  const summary = {
    files: files.length,
    exactFiles: exact.length,
    disagreements: files.length - exact.length,
    entities: exact.reduce((total, file) => total + file.entities.length, 0),
    zeroEntityFiles: exact.filter(({ entities }) => entities.length === 0).length,
  };
  writeFileAtomicSync(destination, JSON.stringify({
    schema: 1, projection: "js-ts-authored-entities-v1", scope: "pinned-whole-file-entity-parity-only",
    language: receipt.language, sourceManifestSha256: manifestSha256,
    originalQualificationSha256: digest(rawReceipt),
    oracle: { name: "typescript", version: ts.version },
    candidate: { executableSha256, oxc: "0.159.0", swcNext: "0.7.0" }, summary, files,
  }, null, 2) + "\n");
  console.log(JSON.stringify(summary));
  if (summary.disagreements) process.exitCode = 1;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try { main(); } catch (error) { console.error(error.message); process.exitCode = 1; }
}
