import assert from "node:assert/strict";
import test from "node:test";
import { difference } from "./record-comparison.mjs";

const first = { kind: "function", name: "f", start: 9, end: 10, group: 9, role: "implementation" };
const second = { kind: "function", name: "g", start: 25, end: 26, group: 25, role: "implementation" };

test("exact qualification records reordered facts as a mismatch even when all identities match", () => {
  const wanted = [first, second];
  const reversed = difference(wanted, [second, first], 32, true);
  assert.equal(reversed.matched, 2);
  assert.equal(reversed.orderMismatch, true);
  assert.equal(difference(wanted, [first, second], 32, true).orderMismatch, false);
  assert.equal(difference(wanted, [second, first], 32, false).orderMismatch, false);
});

test("exact qualification detects wrong metadata and duplicate identities", () => {
  const observed = [{ ...first, role: "signature" }, second, second];
  const result = difference([first, second], observed, 32, true);
  assert.deepEqual(result.metadataDisagreements, [{ probe: observed[0], native: first }]);
  assert.deepEqual(result.extra, [second]);
});
