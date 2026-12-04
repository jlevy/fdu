import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import { compareCommonJsExportSource } from "./compare_javascript_commonjs_exports.mjs";

const typescript = process.env.TYPESCRIPT_DIR;
const oxcDirectory = process.env.OXC_DIR;
const ts = loadTypeScript(typescript);
const oxc = await loadOxc(oxcDirectory);

function project(source) {
  const result = compareCommonJsExportSource(ts, oxc, "fixture.cjs", Buffer.from(source));
  assert.equal(result.status, "exact", JSON.stringify(result));
  return result;
}

function locate(source, text, containing = text) {
  const bytes = Buffer.from(source);
  const within = bytes.indexOf(containing);
  assert.ok(within >= 0, containing);
  const start = bytes.indexOf(text, within);
  assert.ok(start >= within && start < within + Buffer.byteLength(containing), text);
  return [start, start + Buffer.byteLength(text)];
}

test("direct replacement and property writes keep original CommonJS anchors", () => {
  const source = String.raw`#!/usr/bin/env node
// 🦊 Original CRLF and escape spellings.
const named = 1;
function work() {}
class ExportedClass {}
(module["exp\u006frts"] = named);
module.exports.work = work;
exports["class-key"] = (ExportedClass);
`.replace(/\n/gu, "\r\n");
  const wanted = [
    {
      statement: String.raw`module["exp\u006frts"] = named`, lhs: String.raw`module["exp\u006frts"]`,
      base: "module", keys: [["exports", String.raw`"exp\u006frts"`]], rhs: "named", name: "named",
      declaration: "const named", kind: "variable", form: "module_replacement",
    },
    {
      statement: "module.exports.work = work", lhs: "module.exports.work",
      base: "module", keys: [["exports", "exports"], ["work", "work"]], rhs: "work", name: "work",
      declaration: "function work", kind: "function", form: "named_export_property",
    },
    {
      statement: 'exports["class-key"] = (ExportedClass)', lhs: 'exports["class-key"]',
      base: "exports", keys: [["class-key", '"class-key"']], rhs: "(ExportedClass)", name: "ExportedClass",
      declaration: "class ExportedClass", kind: "class", form: "named_export_property",
    },
  ].map(({ statement, lhs, base, keys, rhs, name, declaration, kind, form }) => {
    const span = locate(source, statement);
    const bytes = Buffer.from(source);
    const rhsStart = span[1] - Buffer.byteLength(rhs);
    const nameStart = bytes.indexOf(name, rhsStart);
    return { form, scope: "direct", operator: "=", span, left: locate(source, lhs, statement),
      right: [rhsStart, span[1]], receiver: { name: base, span: locate(source, base, statement) },
      keys: keys.map(([name, key]) => ({ name, span: locate(source, key, lhs) })),
      outcome: { status: "linked", name, span: [nameStart, nameStart + Buffer.byteLength(name)],
        declaration: { kind, name, span: locate(source, name, declaration) } },
    };
  });
  assert.deepEqual(project(source), { status: "exact", assignments: wanted, wrapperDeclarations: [] });
});

test("object syntax preserves shorthand, members, dynamic keys, prototype setters and duplicates", () => {
  const source = `const chosen = 1;
const base = {};
module.exports = {
  chosen,
  "from-local": chosen,
  ["computed"]: chosen,
  [dynamic]: chosen,
  1_0: chosen,
  method() {},
  get thing() { return 1; },
  set thing(value) {},
  ...base,
  __proto__: base,
  ["__proto__"]: chosen,
  "from-local": { other: chosen },
};
`;
  const { assignments } = project(source);
  assert.equal(assignments.length, 1);
  const [{ outcome }] = assignments;
  assert.equal(outcome.status, "object_literal");
  assert.deepEqual(outcome.members.map(({ kind, key, value }) => [kind, key?.name ?? null, value?.status ?? null]), [
    ["shorthand", "chosen", "linked"], ["property", "from-local", "linked"], ["property", "computed", "linked"],
    ["property", null, "linked"], ["property", "10", "linked"], ["method", "method", null], ["getter", "thing", null],
    ["setter", "thing", null], ["spread", null, null], ["prototype_setter", "__proto__", "linked"],
    ["property", "__proto__", "linked"], ["property", "from-local", "opaque_value"],
  ]);
  const [short, alias, computed, dynamic] = outcome.members;
  assert.deepEqual(short.span, locate(source, "chosen", "chosen,"));
  assert.deepEqual(short.key, { name: "chosen", span: short.span });
  assert.deepEqual(short.value, { status: "linked", name: "chosen", span: short.span,
    declaration: { kind: "variable", name: "chosen", span: locate(source, "chosen", "const chosen") } });
  assert.deepEqual(alias.key.span, locate(source, '"from-local"', '"from-local": chosen'));
  assert.deepEqual(computed.key.span, locate(source, '"computed"', '["computed"]'));
  assert.deepEqual(dynamic.key, { name: null, span: locate(source, "dynamic", "[dynamic]") });
});

test("alias, shadow, and rebinding spellings cannot stand in for runtime export objects", () => {
  const source = `const chosen = 1;
var module = replacement;
function exports() {}
const receiverAlias = module.exports;
receiverAlias.ignored = chosen;
exports = replacement;
function inner(module, exports) { module.exports = chosen; exports.shadow += 1; }
if (gate) module.exports = chosen;
module[prop] = chosen;
module.id = chosen;
exports[prop] = chosen;
module.exports.deep.key = chosen;
exports.count += 1;
[exports.embedded = chosen];
({ source: exports.patternDefault = chosen } = data);
module.exports = exports = chosen;
exports.bound = module;
(module?.exports).optional = chosen;
module.exports.direct = chosen;
Object.assign(module.exports, replacement);
exports.count++;
delete exports.direct;
`;
  const result = project(source);
  assert.deepEqual(result.wrapperDeclarations, [
    { kind: "variable", name: "module", span: locate(source, "module", "var module") },
    { kind: "function", name: "exports", span: locate(source, "exports", "function exports") },
  ]);
  assert.deepEqual(result.assignments.map(({ form, scope, outcome }) => [form, scope, outcome.status]), [
    ["wrapper_reassignment", "direct", "wrapper_reassignment"],
    ["module_replacement", "embedded", "outside_direct_scope"],
    ["named_export_property", "embedded", "outside_direct_scope"],
    ["module_replacement", "embedded", "outside_direct_scope"],
    ["dynamic_wrapper_property", "direct", "dynamic_wrapper_property"],
    ["dynamic_export_property", "direct", "dynamic_export_property"],
    ["deep_export_property", "direct", "deep_export_property"],
    ["named_export_property", "direct", "non_simple_assignment"],
    ["named_export_property", "embedded", "outside_direct_scope"],
    ["module_replacement", "direct", "opaque_value"],
    ["wrapper_reassignment", "embedded", "outside_direct_scope"],
    ["named_export_property", "direct", "wrapper_parameter_value"],
    ["named_export_property", "direct", "optional_receiver"],
    ["named_export_property", "direct", "linked"],
  ]);
});

test("same-binding redeclarations defeat a unique anchor while expando writes and shadows preserve it", () => {
  const source = `var repeat = 1;
if (gate) { var repeat; var branchOnly; }
var unique = 1;
function shadow() { var unique; }
{ let unique = 2; }
const expando = () => {};
expando.metadata = 1;
const [destructured] = values;
exports.repeated = repeat;
exports.unique = unique;
exports.expando = expando;
exports.missing = unknown;
exports.branch = branchOnly;
exports.pattern = destructured;
`;
  assert.deepEqual(project(source).assignments.map(({ outcome }) => [outcome.status, outcome.declaration?.name ?? null]), [
    ["multiple_declarations", null], ["linked", "unique"], ["linked", "expando"],
    ["unavailable_declaration", null], ["outside_direct_declaration", null], ["linked", "destructured"],
  ]);
  for (const text of ['"use strict"; const exports = {}; module.exports = exports;', 'export const x = 1;', 'module.exports = ;']) {
    const refused = compareCommonJsExportSource(ts, oxc, "bad.js", Buffer.from(text));
    assert.equal(refused.status, "source_refused");
    assert.equal(refused.assignments, undefined);
  }
  assert.equal(compareCommonJsExportSource(ts, oxc, "non.cjs", Buffer.from([0xff])).status, "source_refused");
  assert.equal(compareCommonJsExportSource(ts, oxc, "non.mjs", Buffer.from("module.exports = 1;")).status, "source_refused");
});

test("the CLI pins all original CommonJS inputs and records zero-assignment files", (t) => {
  const work = mkdtempSync(join(tmpdir(), "fdu-commonjs-export-control-"));
  t.after(() => rmSync(work, { recursive: true }));
  const root = join(work, "sources");
  mkdirSync(root);
  const files = [["exports.js", "const one=1; module.exports = { one };\n"], ["zero.cjs", "const local=1; local.fn=2;\n"]];
  const hash = (data) => createHash("sha256").update(data).digest("hex");
  for (const [file, source] of files) writeFileAtomicSync(join(root, file), source);
  const pin = hash(files.map(([file, source]) => `${JSON.stringify(file)}\t${hash(source)}\n`).join(""));
  const output = join(work, "receipt.json");
  const script = fileURLToPath(new URL("compare_javascript_commonjs_exports.mjs", import.meta.url));
  const run = (pin) => {
    const result = spawnSync(process.execPath, [script, typescript, oxcDirectory, root, pin, output], { encoding: "utf8", timeout: 90_000 });
    if (result.error) throw result.error;
    return result;
  };
  const good = run(pin);
  assert.equal(good.status, 0, good.stderr || good.stdout);
  const report = JSON.parse(readFileSync(output));
  assert.equal(report.summary.exactFiles, 2);
  assert.equal(report.summary.zeroAssignmentFiles, 1);
  assert.deepEqual(report.summary.memberOutcomes, { linked: 1 });
  assert.equal(report.files[1].path, "zero.cjs");
  assert.deepEqual(report.files[1].assignments, []);
  rmSync(output);
  const changed = run("0".repeat(64));
  assert.equal(changed.status, 1, changed.stderr);
  assert.match(changed.stderr, /source inventory differs/u);
  assert.throws(() => readFileSync(output), { code: "ENOENT" });
});
