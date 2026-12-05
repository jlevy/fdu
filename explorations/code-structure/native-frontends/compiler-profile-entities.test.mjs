import assert from "node:assert/strict";
import test from "node:test";
import { loadTypeScript } from "../collect_typescript_declaration_oracle.mjs";
import {
  checkEntityReceipts, compareEntitySource, summarizeEntityComparison,
} from "./compiler-profile-entities.mjs";

const ts = loadTypeScript(process.env.TYPESCRIPT_DIR);
const filename = "source.mts";
const accepted = (entities) => ({ status: 0, stdout: JSON.stringify({ entities }), stderr: "" });
const refused = { status: 2, stdout: "", stderr: "Syntax diagnostic" };

test("the candidate receives the same original bytes and uses exact ordered entity records", () => {
  const raw = Buffer.from("\ufeff// 🦀\r\nclass Outer { method() { function inner() {} } }");
  const outer = raw.indexOf("Outer"), inner = raw.indexOf("inner");
  const rows = [
    { kind: "class", name: "Outer", start: outer, end: outer + 5, owner: null },
    { kind: "function", name: "inner", start: inner, end: inner + 5, owner: outer },
  ];
  const compare = (facts) => compareEntitySource(ts, "probe", filename, raw, (probe, args, options) => {
    assert.equal(probe, "probe");
    assert.deepEqual(args, ["--swc-compiler-profile-entities", "--stdin", filename]);
    assert.equal(options.input, raw);
    return accepted(facts);
  });
  const result = compare(rows);
  assert.equal(result.status, "exact");
  assert.deepEqual(result.oracle.entities, rows);
  assert.deepEqual(result.candidate.entities, rows);
  const unordered = compare(rows.toReversed());
  assert.equal(unordered.status, "disagreement");
  assert.equal(unordered.difference.orderMismatch, true);
  const wrongOwner = compare([rows[0], { ...rows[1], owner: null }]);
  assert.equal(wrongOwner.status, "disagreement");
  assert.equal(wrongOwner.difference.metadataDisagreements.length, 1);
});

test("refusals withhold earlier declarations and stay distinct from errors and exact empty files", () => {
  const valid = Buffer.from("// No authored entities");
  const invalid = Buffer.from("interface Prior { p: number }\nfunction broken(");
  const compare = (raw, run) => compareEntitySource(ts, "probe", filename, raw, () => run);
  const empty = compare(valid, accepted([]));
  const rejected = compare(invalid, refused);
  const unexpectedRejection = compare(valid, refused);
  const unexpectedAdmission = compare(invalid, accepted([]));
  const partial = compare(invalid, { ...refused, stdout: '{"entities":[]}' });
  const processError = compare(invalid, { status: 1, stderr: "usage: javascript-probe" });
  assert.deepEqual(rejected.oracle.entities, []);
  assert.deepEqual(rejected.candidate.entities, []);
  assert.equal(partial.candidate.reason, "source refusal emitted stdout");
  assert.deepEqual(summarizeEntityComparison([
    empty, rejected, unexpectedRejection, unexpectedAdmission, partial, processError,
  ]), {
    files: 6, exact: 1, agreed_refusal: 1, disagreement: 2, native_error: 2,
    entities: 0, acceptedZeroFiles: 1,
  });
});

test("the hosted gate requires each cohort, the pinned build, and the observed file outcomes", () => {
  const executableSha256 = "a".repeat(64);
  const counts = [
    ["typescript-contexts", 225, 140], ["tbd-typescript", 391, 0],
    ["radix-tsx", 6, 0], ["typescript-enums", 2, 0], ["vscode-computed-members", 1, 0],
    ["typescript-alias-import-types", 3, 0], ["typescript-es5", 1, 0],
  ];
  const receipts = new Map(counts.map(([name, exact, refusedCount]) => {
    const files = [
      ...Array.from({ length: exact }, () => ({
        bytes: 0, status: "exact",
        oracle: { status: "accepted", diagnostics: [], entities: [] },
        candidate: { status: "accepted", diagnostics: "", entities: [] },
      })),
      ...Array.from({ length: refusedCount }, () => ({
        bytes: 0, status: "agreed_refusal",
        oracle: { status: "native_rejected", diagnostics: [{ code: 1000 }], entities: [] },
        candidate: { status: "source_refused", diagnostics: "Syntax diagnostic", entities: [] },
      })),
    ];
    return [name, {
      profile: "typescript-5.9.3-syntactic/1", projection: "js-ts-authored-entities-v1",
      candidate: { mode: "--swc-compiler-profile-entities --stdin", executableSha256 },
      summary: summarizeEntityComparison(files), files,
    }];
  }));
  function readReceipt(name) {
    if (!receipts.has(name)) throw new Error("Missing receipt");
    return receipts.get(name);
  }
  assert.deepEqual(checkEntityReceipts(readReceipt, executableSha256), []);
  // Alter the raw outcome without touching its stored verdict or summary.
  receipts.get("typescript-contexts").files[0].candidate = {
    status: "source_refused", diagnostics: "Extra refusal", entities: [],
  };
  receipts.get("tbd-typescript").candidate.executableSha256 = "b".repeat(64);
  receipts.delete("typescript-es5");
  assert.deepEqual(checkEntityReceipts(readReceipt, executableSha256).map((message) => message.split(":")[0]),
    ["typescript-contexts", "tbd-typescript", "typescript-es5"]);
});
