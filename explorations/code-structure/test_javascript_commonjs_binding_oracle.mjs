import assert from "node:assert/strict";
import test from "node:test";
import { projectBindings } from "./collect_javascript_commonjs_binding_oracle.mjs";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";

const ts = loadTypeScript(process.env.TYPESCRIPT_DIR);
assert.equal(process.version, "v24.18.0");

test("wrapper bindings, shadowing and unavailable dynamic scopes stay distinct", () => {
  const source = Buffer.from(String.raw`#!/usr/bin/env node
// λ 🦀
re\u0071uire("wrapper");
function parameter(require) { require("parameter"); }
function binding({require}) { require("destructuring"); }
function defaults(value = require("default")) {
  var require = replacement;
  require("function body");
}
{ let require = replacement; require("block"); }
try {} catch (require) { require("catch"); }
class Computed { [require("computed")]() {} }
with (other) {
  require("with");
  const nested = () => require("with closure");
}
var require;
require("redeclaration");
require = replacement;
(require)?.("same lexical binding");
throw new Error("The oracle must never run this source");
`);
  const report = projectBindings(ts, "bounds.cjs", source);
  assert.equal(report.status, "observed");
  assert.deepEqual(report.calls.map(({ request, binding }) => [request.specifier, binding]), [
    ["wrapper", "wrapper_parameter"],
    ["parameter", "local_binding"],
    ["destructuring", "local_binding"],
    ["default", "wrapper_parameter"],
    ["function body", "local_binding"],
    ["block", "local_binding"],
    ["catch", "local_binding"],
    ["computed", "wrapper_parameter"],
    ["with", "compiler_unqualified"],
    ["with closure", "compiler_unqualified"],
    ["redeclaration", "wrapper_parameter"],
    ["same lexical binding", "wrapper_parameter"],
  ]);
  assert.equal(source.subarray(...report.calls[0].callee).toString("utf8"), "re\\u0071uire");
  assert.equal(source.subarray(...report.calls[0].call).toString("utf8"), 're\\u0071uire("wrapper")');
});

test("rejected source does not produce a partial binding receipt", () => {
  for (const source of [
    'require("before failure"); let require = replacement;',
    'require("before failure"); export default missing;',
    '"use strict"; require("before failure"); with (other) {}',
  ]) {
    const result = projectBindings(ts, "invalid.cjs", Buffer.from(source));
    assert.equal(result.status, "source_refused");
    assert.equal("calls" in result, false);
  }
  assert.deepEqual(projectBindings(ts, "empty.cjs", Buffer.from("module.require('member');")),
    { status: "observed", calls: [] });
});
