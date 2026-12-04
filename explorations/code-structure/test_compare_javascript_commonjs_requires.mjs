import assert from "node:assert/strict";
import test from "node:test";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { compareSource, projectRequireCalls } from "./compare_javascript_commonjs_requires.mjs";

const ts = loadTypeScript(process.env.TYPESCRIPT_DIR);
const candidate = process.env.JAVASCRIPT_PROBE;
assert.ok(candidate, "set JAVASCRIPT_PROBE to the compiled Rust executable");
assert.equal(process.version, "v24.18.0");

test("require syntax preserves literal values, original bytes and argument shapes", () => {
  const raw = Buffer.from(String.raw`#!/usr/bin/env node
// 🦀
(re\u0071uire)(("\x2e/local"));
require?.("lone\ud800");
function shadow(require) { return require("shadowed"); }
require("extra", settings);
require(...arguments);
require();
require(variable);
require(` + "`template`" + String.raw`);
require(require("./inner"));
module.require("member");
require.resolve("method");
(0, require)("indirect");
new require("constructor");
throw new Error("The parser must not run this source");
`);
  const report = compareSource(ts, candidate, "scope.cjs", raw);
  assert.equal(report.status, "exact", JSON.stringify(report));
  const written = (span) => raw.subarray(...span).toString("utf8");
  assert.deepEqual(report.calls.map(({ optional, arguments: count, request, callee }) => [
    written(callee), optional, count, request.kind, request.specifier ?? null,
  ]), [
    ["re\\u0071uire", false, 1, "quoted", "./local"],
    ["require", true, 1, "quoted", "lone\ud800"],
    ["require", false, 1, "quoted", "shadowed"],
    ["require", false, 2, "quoted", "extra"],
    ["require", false, 1, "spread", null],
    ["require", false, 0, "missing", null],
    ["require", false, 1, "expression", null],
    ["require", false, 1, "expression", null],
    ["require", false, 1, "expression", null],
    ["require", false, 1, "quoted", "./inner"],
  ]);
  assert.deepEqual(report.calls.map(({ call }) => written(call)).slice(0, 2), [
    '(re\\u0071uire)(("\\x2e/local"))', 'require?.("lone\\ud800")',
  ]);
  assert.deepEqual(report.calls.map(({ request }) => request.span && written(request.span)).slice(4), [
    "...arguments", undefined, "variable", "`template`", 'require("./inner")', '"./inner"',
  ]);
});

test("CommonJS syntax admission uses the wrapper and refuses a valid prefix of bad input", () => {
  for (const source of [
    'require("prefix"); import value from "pkg";',
    'require("prefix"); let require = undefined;',
    'require("prefix"); class Invalid extends super.Missing {}',
    'require("prefix"); const = 1;',
  ]) {
    assert.equal(projectRequireCalls(ts, "invalid.cjs", Buffer.from(source)).status, "source_refused");
    assert.equal(compareSource(ts, candidate, "invalid.cjs", Buffer.from(source)).status, "source_refused");
  }
  const raw = Buffer.from('\uFEFF/* λ */ return require("valid");\r\n');
  const report = compareSource(ts, candidate, "return.js", raw);
  assert.equal(report.status, "exact", JSON.stringify(report));
  assert.equal(raw.subarray(...report.calls[0].call).toString("utf8"), 'require("valid")');
  assert.equal(projectRequireCalls(ts, "invalid.cjs", Buffer.from([0xff])).status, "source_refused");
  assert.equal(projectRequireCalls(ts, "bad.mjs", Buffer.from("require('x')")).status, "source_refused");
});

test("legacy literals follow the Node wrapper's strictness", () => {
  const statements = String.raw`require("\01"); require("\08"); require("\8"); require("\9");
require(010); require(08); require(09);`;
  const raw = Buffer.from(statements);
  const report = compareSource(ts, candidate, "sloppy.cjs", raw);
  assert.equal(report.status, "exact", JSON.stringify(report));
  assert.deepEqual(report.calls.slice(0, 4).map(({ request }) => request.specifier), [
    "\u0001", "\u00008", "8", "9",
  ]);
  assert.deepEqual(report.calls.slice(4).map(({ request }) => [
    request.kind, raw.subarray(...request.span).toString("utf8"),
  ]), [["expression", "010"], ["expression", "08"], ["expression", "09"]]);
  for (const source of ['"use strict"; ' + statements, 'function f() { "use strict"; ' + statements + '}']) {
    assert.equal(compareSource(ts, candidate, "strict.cjs", Buffer.from(source)).status, "source_refused");
  }
});

test("a TypeScript refusal of valid Node syntax yields no partial comparison", () => {
  for (const marker of ["<!--", "-->"]) {
    const raw = Buffer.from(`${marker} require("comment")\nrequire("original");\n`);
    assert.equal(compareSource(ts, candidate, "legacy-comment.cjs", raw).status, "oracle_refused");
  }
});
