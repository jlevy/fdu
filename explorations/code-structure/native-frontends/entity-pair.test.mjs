import assert from "node:assert/strict";
import test from "node:test";
import { classifyNativeRun, compareProjections } from "./entity-pair.mjs";

const entities = [
  { kind: "function", name: "decoratorChild", start: 18, end: 32, owner: 57 },
  { kind: "class", name: "Owner", start: 57, end: 62, owner: null },
  { kind: "function", name: "nested", start: 80, end: 86, owner: 57 },
];
const oracle = { status: "accepted", diagnostics: [], entities };
const run = (payload, status = 0) => ({
  status, signal: null, stdout: JSON.stringify(payload), stderr: "",
});
const accepted = (rows = entities) => classifyNativeRun(run({ entities: rows }));

test("complete ordered rows agree even when a decorator child precedes its owner", () => {
  assert.deepEqual(compareProjections(oracle, accepted(), accepted()), { status: "exact", entities });
  const empty = { status: "accepted", diagnostics: [], entities: [] };
  assert.deepEqual(compareProjections(empty, accepted([]), accepted([])), { status: "exact", entities: [] });
});

test("matching counts cannot conceal wrong fields, owners, duplicates, or order", () => {
  const mutations = [
    (rows) => { rows[0].kind = "class"; },
    (rows) => { rows[0].name = "wrong"; },
    (rows) => { rows[0].start++; },
    (rows) => { rows[0].end++; },
    (rows) => { rows[0].owner = null; },
    (rows) => { rows.reverse(); },
    (rows) => { rows[1] = rows[0]; },
    (rows) => { rows.pop(); },
    (rows) => { rows.push({ ...rows[0], start: 100, end: 114 }); },
  ];
  for (const mutate of mutations) {
    const rows = structuredClone(entities);
    mutate(rows);
    for (const backend of ["oxc", "swcNext"]) {
      const native = { oxc: accepted(), swcNext: accepted() };
      native[backend] = accepted(rows);
      const compared = compareProjections(oracle, native.oxc, native.swcNext);
      assert.equal(compared.status, "disagreement", `${backend}: ${JSON.stringify(rows)}`);
      assert.equal(compared[backend].status, "disagreement");
    }
  }
});

test("native payload shape cannot omit a field or introduce unqualified fields", () => {
  const missingOwner = structuredClone(entities);
  delete missingOwner[0].owner;
  const extraField = structuredClone(entities);
  extraField[0].flags = [];
  const invalidType = structuredClone(entities);
  invalidType[0].start = "18";
  for (const payload of [
    { entities: missingOwner }, { entities: extraField }, { entities: invalidType },
    { entities, census: {} }, { entities: null }, { entities: [null] },
  ]) {
    assert.equal(classifyNativeRun(run(payload)).status, "native_error");
  }
});

test("native source refusal emits a diagnostic and no projection", () => {
  const refused = { status: 2, signal: null, stdout: "", stderr: "source diagnostic" };
  assert.deepEqual(classifyNativeRun(refused), { status: "source_refused" });
  for (const invalid of [
    { ...refused, stdout: "\n" },
    { ...refused, stderr: "" },
    { ...refused, stderr: " \n" },
    { ...refused, stdout: JSON.stringify({ entities }) },
    { ...refused, status: 1 },
    { ...refused, status: null, signal: "SIGABRT" },
    { ...refused, error: new Error("deadline") },
    { ...refused, status: 0, stdout: "not JSON" },
    { ...refused, status: 0, stdout: "" },
    { ...refused, status: 0, stdout: JSON.stringify({ entities }), stderr: "unexpected diagnostic" },
  ]) {
    assert.equal(classifyNativeRun(invalid).status, "native_error");
  }
});

test("refusal parity never grades a crash, emitted prefix, or admission difference as exact", () => {
  const reference = { status: "native_rejected", diagnostics: [{ code: "syntax" }], entities: [] };
  const refused = { status: "source_refused" };
  assert.deepEqual(compareProjections(reference, refused, refused), { status: "source_refused" });
  const silent = classifyNativeRun({ status: 2, signal: null, stdout: "", stderr: "" });
  assert.equal(compareProjections(reference, silent, silent).status, "disagreement");
  for (const actual of [accepted(), { status: "native_error", reason: "crashed" }]) {
    assert.equal(compareProjections(reference, actual, refused).status, "disagreement");
    assert.equal(compareProjections(reference, refused, actual).status, "disagreement");
  }
  assert.equal(compareProjections(oracle, refused, refused).status, "disagreement");
  const sameWrongRows = accepted(entities.map((row) => ({ ...row, owner: null })));
  assert.equal(compareProjections(oracle, sameWrongRows, sameWrongRows).status, "disagreement");
});
