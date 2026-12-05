import assert from "node:assert/strict";
import test from "node:test";
import { summarizeContextAdmissions } from "./compare_typescript_syntax_admission.mjs";
import { syntaxContextFixtures } from "./fixtures/typescript-syntax-contexts.mjs";

test("the registered contexts cover the complete spelling, role, and filename grid", () => {
  const cases = syntaxContextFixtures();
  assert.equal(cases.length, 365);
  assert.equal(new Set(cases.map(({ id }) => id)).size, cases.length);
  const byFile = Map.groupBy(cases, ({ filename }) => filename);
  assert.deepEqual([...byFile.keys()], ["context.ts", "context.tsx", "context.cts", "context.mts", "context.d.ts"]);
  for (const [filename, rows] of byFile) {
    const families = Map.groupBy(rows, ({ family }) => family);
    assert.deepEqual([...families].map(([family, specimens]) => [family, specimens.length]), [
      ["binding", 24], ["constructor", 9], ["index", 40],
    ]);
    assert.ok(rows.every(({ source }) => source.startsWith("interface Prior { p: number } enum PriorE { A }\n")));
    const escaped = rows.find(({ id }) => id === "constructor/escaped/" + filename);
    assert.match(escaped.source, /construc\\u0074or/u);
    const quoted = rows.find(({ id }) => id === "constructor/quoted-escaped/" + filename);
    assert.match(quoted.source, /"construc\\u0074or"/u);
  }
});

test("the summary counts both disagreement directions and unmeasured optional parsers", () => {
  const admitted = { admitted: true }, refused = { admitted: false };
  const rows = [
    { family: "constructor", typescript: admitted, native: refused, swcNext: admitted, legacyOxc: refused, alignedOxc: null },
    { family: "constructor", typescript: refused, native: admitted, swcNext: refused, legacyOxc: refused, alignedOxc: null },
  ];
  const { constructor: summary } = summarizeContextAdmissions(rows);
  assert.deepEqual(summary, {
    cases: 2,
    comparisons: {
      native: { agrees: 0, extraAdmissions: 1, extraRefusals: 1, unmeasured: 0 },
      swcNext: { agrees: 2, extraAdmissions: 0, extraRefusals: 0, unmeasured: 0 },
      legacyOxc: { agrees: 1, extraAdmissions: 0, extraRefusals: 1, unmeasured: 0 },
      alignedOxc: { agrees: 0, extraAdmissions: 0, extraRefusals: 0, unmeasured: 2 },
    },
  });
});
