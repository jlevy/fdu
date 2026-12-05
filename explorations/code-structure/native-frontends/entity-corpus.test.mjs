import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import test from "node:test";
import { qualifiedFiles } from "./entity-corpus.mjs";

const sha256 = (text) => createHash("sha256").update(text).digest("hex");
const probe = sha256("probe");
const typescript = "5.9.3";

function file(source, raw, records) {
  return {
    source, bytes: Buffer.byteLength(raw), sha256: sha256(raw), complete: true,
    authoredEntities: {
      nativeFacts: records, matched: records, missing: [], extra: [],
      metadataDisagreements: [], orderMismatch: false,
    },
  };
}

const cases = [
  file("src/empty.ts", "", 0),
  file("src/full.ts", "class C {}", 1),
];
const manifest = sha256(cases.map(({ source, sha256 }) => `${JSON.stringify(source)}\t${sha256}\n`).join(""));
const receipt = {
  schema: 1, language: "typescript", sourceManifestSha256: manifest,
  candidate: { protocol: "source-bytes-stdin", executableSha256: probe },
  summary: { files: cases.length }, cases,
  authoredEntityComparison: {
    oracle: { name: "typescript", version: typescript },
    summary: { exactCompleteFiles: cases.length, nativeFacts: 1 },
  },
};

test("binds every original, including the empty file, to the pinned inventory", () => {
  const files = qualifiedFiles(receipt, manifest, probe, typescript);
  assert.deepEqual(files.map(({ source, bytes, expectedEntities }) => [source, bytes, expectedEntities]), [
    ["src/empty.ts", 0, 0],
    ["src/full.ts", 10, 1],
  ]);
});

test("refuses another tool, manifest, or reference", () => {
  assert.throws(() => qualifiedFiles(receipt, manifest, sha256("other"), typescript), /another probe/);
  assert.throws(() => qualifiedFiles(receipt, sha256("other"), probe, typescript), /another inventory/);
  assert.throws(() => qualifiedFiles(receipt, manifest, probe, "5.9.2"));
});

test("refuses incomplete, altered, or traversal-containing inventory", () => {
  for (const [mutate, error] of [
    [(copy) => { copy.cases.pop(); }, /incomplete original/],
    [(copy) => { copy.cases[0] = copy.cases[1]; }, /duplicate original source/],
    [(copy) => { copy.cases.reverse(); }, /inventory changed/],
    [(copy) => { copy.cases[0].sha256 = sha256("late mutation"); }, /inventory changed/],
    [(copy) => { copy.cases[0].source = "../outside.ts"; }, /invalid original source path/],
    [(copy) => { copy.cases[0].authoredEntities.orderMismatch = true; }, /inexact original/],
    [(copy) => { copy.authoredEntityComparison.summary.nativeFacts++; }, /entity count differs/],
  ]) {
    const copy = structuredClone(receipt);
    mutate(copy);
    assert.throws(() => qualifiedFiles(copy, manifest, probe, typescript), error);
  }
});
