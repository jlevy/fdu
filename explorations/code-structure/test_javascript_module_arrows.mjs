import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import test from "node:test";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import { projectModuleArrows } from "./collect_javascript_module_arrow_oracle.mjs";
import { classifyNativeRun, compareProjections, compareSource, projectOxcModuleArrows } from "./compare_javascript_module_arrows.mjs";
import { compareSource as compareClassExpressions } from "./compare_javascript_class_expressions.mjs";
import { compareSource as compareFunctionExpressions } from "./compare_javascript_function_expressions.mjs";

const ts = loadTypeScript(process.env.TYPESCRIPT_DIR);
const oxc = await loadOxc(process.env.OXC_DIR);
const candidate = process.env.JAVASCRIPT_PROBE;
assert.equal(process.version, "v24.18.0");

function check(path, raw) {
  const result = compareSource(ts, oxc, candidate, path, raw);
  assert.equal(result.status, candidate ? "exact" : "reference_exact", JSON.stringify(result));
  return result;
}

test("direct statements preserve binding kind, exported and async syntax and original ranges", () => {
  const original = String.raw`// café 🦀
export const \u0066 = async x => x + 1, plain = () => { return 2; };
let next = value => ({value});
var view = () => <div />;
throw new Error("must not execute source");
`;
  for (const ending of ["\n", "\r\n", "\r"]) for (const bom of ["", "\ufeff"]) {
    const raw = Buffer.from(bom + original.replaceAll("\n", ending));
    for (const extension of ["js", "jsx", "mjs"]) {
      const { arrows, census } = check(`fixture.${extension}`, raw);
      const text = (span) => raw.subarray(...span).toString();
      assert.deepEqual(arrows.map((item) => [item.kind, item.name, item.async, item.exported,
        text(item.nameSpan), text(item.arrowSpan), text(item.bodySpan)]), [
        ["const", "f", true, true, String.raw`\u0066`, "async x => x + 1", "x + 1"],
        ["const", "plain", false, true, "plain", "() => { return 2; }", "{ return 2; }"],
        ["let", "next", false, false, "next", "value => ({value})", "({value})"],
        ["var", "view", false, false, "view", "() => <div />", "<div />"],
      ]);
      assert.deepEqual(census, { arrows: 4, directIdentifierBindings: 4 });
    }
  }
});

test("direct syntax membership excludes wrappers, nested bindings and indirect naming", () => {
  const raw = Buffer.from(`
const direct = () => 1, wrapped = (() => 2);
const conditional = flag ? () => 3 : () => 4;
const { fallback = () => 5 } = object;
const bag = { callback: () => 6 };
assigned = () => 7;
consume(() => 8);
(() => { const nestedWithoutNamedOwner = () => 9; })();
function outer() { const nested = () => 10; }
{ const block = () => 11; }
for (let loop = () => 12; false;) {}
class C { field = () => 13; static { const local = () => 14; } }
export default () => 15;
`);
  const { arrows, census } = check("scope.js", raw);
  assert.deepEqual(arrows.map(({ name }) => name), ["direct"]);
  assert.deepEqual(census, { arrows: 16, directIdentifierBindings: 6 });
});

test("script dialect permits direct statements but not module syntax or wrappers", () => {
  const result = check("script.cjs", Buffer.from("const f = async () => 1;"));
  assert.equal(result.arrows.length, 1);
  assert.equal(result.arrows[0].exported, false);
  for (const source of ["export const f = () => 1;", "return; const f = () => 1;"]) {
    assert.equal(projectModuleArrows(ts, "script.cjs", Buffer.from(source)).status, "source_refused");
  }
});

test("context grammar refuses await, yield and module declarations before emitting facts", () => {
  const cases = [
    ["script.cjs", "await 1; const f = () => 1;"],
    ["script.cjs", "for await (const a of xs) {} const f = () => 1;"],
    ["script.cjs", 'import value from "pkg"; const f = () => 1;'],
    ["script.cjs", '{ import value from "pkg"; } const f = () => 1;'],
    ["scope.js", '{ import value from "pkg"; } const f = () => 1;'],
    ["scope.js", "const f = () => await 1;"],
    ["scope.jsx", "const f = () => <div>{await 1}</div>;"],
    ["scope.js", "const f = () => { for await (const a of xs) {} };"],
    ["scope.js", "async function outer() { const f = () => await 1; }"],
    ["scope.js", "async function outer() { function inner() { await 1; } }"],
    ["scope.js", "const f = () => yield 1;"],
    ["scope.js", "function* outer() { const f = () => yield 1; }"],
    ["scope.js", "class C { field = await 1; } const f = () => 1;"],
    ["scope.js", "async function outer() { class C { field = await 1; } }"],
    ["scope.js", "export using f = () => 1;"],
    ["scope.js", "export await using f = () => 1;"],
  ];
  for (const [path, source] of cases) {
    const raw = Buffer.from(source);
    assert.equal(projectModuleArrows(ts, path, raw).status, "source_refused", `TS: ${source}`);
    assert.equal(projectOxcModuleArrows(oxc, path, raw).status, "source_refused", `Oxc: ${source}`);
    assert.equal(compareSource(ts, oxc, candidate, path, raw).status, "source_refused", source);
  }
});

test("async and generator contexts reset at bodies without rejecting evaluated class keys", () => {
  const cases = [
    ["scope.js", "await 1; for await (const value of xs) {} const f = () => 1;"],
    ["scope.js", "const f = async () => { await 1; for await (const value of xs) {} };"],
    ["scope.jsx", "const f = async () => <div>{await value}</div>;"],
    ["script.cjs", "const f = async () => { await 1; for await (const value of xs) {} };"],
    ["script.cjs", 'const f = () => import("./lazy.js");'],
    ["script.cjs", "const await = 1, yield = 2; const f = () => await + yield;"],
    ["scope.js", "function* outer() { yield 1; const nested = function* () { yield 2; }; } const f = () => 1;"],
    ["scope.js", "async function outer() { class C { [await key]() {} [await key] = 1; field = async () => await 2; } } const f = () => 1;"],
    ["scope.js", "function* outer() { class C { [yield key]() {} [yield key] = 1; } } const f = () => 1;"],
    ["scope.js", "class C { static { const nested = async () => await 1; } } const f = () => 1;"],
  ];
  for (const [path, source] of cases) assert.equal(check(path, Buffer.from(source)).arrows.length, 1, source);
});

test("restricted regions refuse the entire source across all three opt-in projections", () => {
  const prefix = "const goodArrow = () => 1, GoodClass = class {}, goodFunction = function() {}; ";
  for (const source of [
    "async function outer() { class C { static { await 1; } } }",
    "class C { static { await 1; } }",
    "async function outer() { class C { static { for await (const x of xs) {} } } }",
    "async function outer() { class C { static { await using x = resource; } } }",
    "function* outer() { class C { static { yield 1; } } }",
    "const f = async (value = await 1) => value;",
    "async function f(value = await 1) {}",
    "const f = async function(value = await 1) {};",
    "const object = { async method(value = await 1) {} };",
    "class C { async method(value = await 1) {} }",
    "function* generator(value = yield 1) {} const f = () => 1;",
    "const f = function*(value = yield 1) {};",
    "const object = { *method(value = yield 1) {} };",
    "class C { *method(value = yield 1) {} }",
    "const f = async (value = class { [await key]() {} }) => value;",
    "function* generator(value = class { [yield key]() {} }) {}",
    "async function outer() { class C { static { class Inner { [await key]() {} } } } }",
  ]) {
    const raw = Buffer.from(prefix + source);
    const syntax = spawnSync(process.execPath, ["--check", "--input-type=module"], { input: raw });
    assert.ifError(syntax.error);
    assert.equal(syntax.status, 1, `Node syntax: ${source}`);
    for (const extension of ["js", "jsx", "mjs", "cjs"]) {
      for (const compare of [compareSource, compareClassExpressions, compareFunctionExpressions]) {
        const result = compare(ts, oxc, candidate, `restricted.${extension}`, raw);
        assert.equal(result.status, "source_refused", `${extension}: ${source}: ${JSON.stringify(result)}`);
        for (const projection of [result.reference, result.second, result.native].filter(Boolean)) {
          assert.equal(projection.arrows, undefined);
          assert.equal(projection.expressions, undefined);
          assert.equal(projection.census, undefined);
        }
      }
    }
  }
});

test("restricted regions preserve nested function bodies and evaluated outer class keys", () => {
  for (const source of [
    "const f = async (value = async () => await 1) => value;",
    "async function f(value = async function() { await 1; }) {}",
    "function* f(value = function*() { yield 1; }) {}",
    "const object = { async method(value = async () => await 1) {} };",
    "class C { *method(value = function*() { yield 1; }) {} }",
    "const f = async (value = class { field = async () => await 1; }) => value;",
    "function* f(value = class { field = function*() { yield 1; }; }) {}",
    "class C { static { using x = resource; const f = async () => { await using y = resource; for await (const z of xs) {} }; } }",
    "async function outer() { class C { [await key]() {} [await key] = async () => await 1; } }",
    "function* outer() { class C { [yield key]() {} [yield key] = function*() { yield 1; }; } }",
    "const f = async (value = class { static { const nested = async () => await 1; } }) => value;",
  ]) {
    const raw = Buffer.from(source);
    const syntax = spawnSync(process.execPath, ["--check", "--input-type=module"], { input: raw });
    assert.ifError(syntax.error);
    assert.equal(syntax.status, 0, `Node syntax: ${source}: ${syntax.stderr}`);
    for (const extension of ["js", "jsx", "mjs", "cjs"]) {
      for (const compare of [compareSource, compareClassExpressions, compareFunctionExpressions]) {
        const result = compare(ts, oxc, candidate, `nested.${extension}`, raw);
        assert.equal(result.status, candidate ? "exact" : "reference_exact", `${extension}: ${source}: ${JSON.stringify(result)}`);
      }
    }
  }
});

test("refusal discards every fact and never accepts TypeScript or invalid bytes", () => {
  for (const [path, raw] of [
    ["bad.js", Buffer.from("const good = () => 1; const = ;")],
    ["bad.js", Buffer.from("const good = () => 1; const typed: number = 1;")],
    ["bad.js", Buffer.from("const good = () => 1; return;")],
    ["bad.ts", Buffer.from("const good = () => 1;")],
    ["bad.jsx", Buffer.from([0xff])],
  ]) {
    const projected = projectModuleArrows(ts, path, raw);
    assert.equal(projected.status, "source_refused", path);
    assert.equal(projected.arrows, undefined);
    const reference = projectOxcModuleArrows(oxc, path, raw);
    assert.equal(reference.status, "source_refused", path);
    assert.equal(reference.arrows, undefined);
    if (candidate) assert.equal(compareSource(ts, oxc, candidate, path, raw).status, "source_refused");
  }
});

test("refusal requires exit two and an empty native payload", () => {
  const reference = { status: "source_refused" };
  const run = (status, body) => classifyNativeRun({
    status, stdout: Buffer.from(body), stderr: Buffer.alloc(0),
  });
  assert.equal(compareProjections(reference, reference, run(2, "")).status, "source_refused");
  assert.equal(compareProjections(reference, reference, run(2, "{}")).status, "disagreement");
  const forged = JSON.stringify({ status: "source_refused", arrows: [{ name: "fabricated" }] });
  assert.equal(compareProjections(reference, reference, run(0, forged)).status, "disagreement");
  assert.equal(compareProjections(reference, reference, JSON.parse(forged)).status, "disagreement");
});

test("comparison fails dropped, extra, reordered, wrong-span and wrong-census native facts", () => {
  const raw = Buffer.from("const first = x => x, second = async () => 2;");
  const reference = projectModuleArrows(ts, "controls.js", raw);
  const second = projectOxcModuleArrows(oxc, "controls.js", raw);
  for (const change of [
    (value) => value.arrows.pop(),
    (value) => value.arrows.push(value.arrows[0]),
    (value) => value.arrows.reverse(),
    (value) => value.arrows[0].nameSpan[0]++,
    (value) => value.arrows[0].bodySpan[1]++,
    (value) => { value.arrows[1].async = false; },
    (value) => value.census.directIdentifierBindings++,
  ]) {
    const corrupted = structuredClone(reference);
    change(corrupted);
    assert.equal(compareProjections(reference, second, corrupted).status, "disagreement");
  }
  assert.equal(compareProjections(reference, second, { status: "source_refused" }).status, "disagreement");
});
