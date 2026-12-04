// Compare the named projection, retaining duplicate and order evidence.
import assert from "node:assert/strict";
import { isDeepStrictEqual } from "node:util";

export function difference(wanted, actual, stopOffset, ordered) {
  const key = ({ kind, name, start, end }) => JSON.stringify([kind, name, start, end]);
  const expected = new Map(wanted.map((fact) => [key(fact), fact]));
  assert.equal(expected.size, wanted.length, "duplicate native identity");
  const extra = [];
  const metadataDisagreements = [];
  let matched = 0;
  for (const fact of actual) {
    const identity = key(fact);
    const native = expected.get(identity);
    if (native === undefined) {
      extra.push(fact);
    } else {
      matched++;
      expected.delete(identity);
      const metadataMatches = ordered ? isDeepStrictEqual(fact, native)
        : fact.group === native.group && fact.role === native.role;
      if (!metadataMatches) {
        metadataDisagreements.push({ probe: fact, native });
      }
    }
  }
  const missing = [...expected.values()];
  const orderMismatch = Boolean(ordered && !missing.length && !extra.length &&
    !metadataDisagreements.length && !isDeepStrictEqual(wanted, actual));
  return {
    nativeFacts: wanted.length, matched, missing, extra, metadataDisagreements, orderMismatch,
    missingPastStop: missing.filter(({ end }) => end > stopOffset).length,
  };
}
