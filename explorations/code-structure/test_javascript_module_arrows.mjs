import assert from "node:assert/strict";
import test from "node:test";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import { projectModuleArrows } from "./collect_javascript_module_arrow_oracle.mjs";
import { classifyNativeRun, compareProjections, compareSource, projectOxcModuleArrows } from "./compare_javascript_module_arrows.mjs";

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
