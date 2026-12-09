import assert from "node:assert/strict";
import test from "node:test";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import { projectClassExpressions } from "./collect_javascript_class_expression_oracle.mjs";
import { compareOriginals, compareProjections, compareSource, projectOxcClassExpressions } from "./compare_javascript_class_expressions.mjs";

const ts = loadTypeScript(process.env.TYPESCRIPT_DIR);
const oxc = await loadOxc(process.env.OXC_DIR);
const candidate = process.env.JAVASCRIPT_PROBE;
assert.equal(process.version, "v24.18.0");

function check(path, raw) {
  const result = compareSource(ts, oxc, candidate, path, raw);
  assert.equal(result.status, candidate ? "exact" : "reference_exact", JSON.stringify(result));
  return result;
}

test("every class expression retains its internal name, separate binding and declaration owner", () => {
  const original = String.raw`// café 🦀
const Outside = class \u004eamed extends makeBase() { method() { return <div/>; } };
function Enclosing() {
  const Outer = class Inner extends (class Base {}) { field = class {}; method() { return class MethodValue {}; } };
  const Wrapped = (class Wrapped {});
  const Through = function Ignored() { return class Returned {}; };
  class Declaration extends (class Heritage {}) { [class Key {}]() { return class InMethod {}; } }
  return <Panel item={class View {}}/>;
}
export default class Default {}
`;
  for (const ending of ["\n", "\r\n", "\r"]) for (const bom of ["", "\ufeff"]) {
    const raw = Buffer.from(bom + original.replaceAll("\n", ending));
    for (const extension of ["js", "jsx", "mjs"]) {
      const { expressions, census } = check(`scope.${extension}`, raw);
      const text = (span) => raw.subarray(...span).toString();
      assert.deepEqual(expressions.map(({ internalName, binding, owner }) => [
        internalName?.name ?? null, internalName ? text(internalName.span) : null,
        binding ? [binding.kind, binding.name, text(binding.span)] : null,
        owner ? [owner.kind, owner.name, text(owner.span)] : null,
      ]), [
        ["Named", String.raw`\u004eamed`, ["const", "Outside", "Outside"], null],
        ["Inner", "Inner", ["const", "Outer", "Outer"], ["function", "Enclosing", "Enclosing"]],
        ["Base", "Base", null, ["function", "Enclosing", "Enclosing"]],
        [null, null, null, ["function", "Enclosing", "Enclosing"]],
        ["MethodValue", "MethodValue", null, ["function", "Enclosing", "Enclosing"]],
        ["Wrapped", "Wrapped", null, ["function", "Enclosing", "Enclosing"]],
        ["Returned", "Returned", null, ["function", "Enclosing", "Enclosing"]],
        ["Heritage", "Heritage", null, ["class", "Declaration", "Declaration"]],
        ["Key", "Key", null, ["class", "Declaration", "Declaration"]],
        ["InMethod", "InMethod", null, ["class", "Declaration", "Declaration"]],
        ["View", "View", null, ["function", "Enclosing", "Enclosing"]],
      ]);
      assert.deepEqual(census, { expressions: 11, named: 10, directIdentifierBindings: 2, withOwner: 10 });
      assert.equal(text(expressions[0].span), String.raw`class \u004eamed extends makeBase() { method() { return <div/>; } }`);
      assert.equal(text(expressions[2].span), "class Base {}");
      assert.equal(text(expressions[3].span), "class {}");
      assert.equal(text(expressions[5].span), "class Wrapped {}");
      assert.equal(text(expressions[10].span), "class View {}");
    }
  }
});

test("equal spellings are distinct anchors and anonymous expressions never disappear", () => {
  const raw = Buffer.from(`function Same() { const Same = class Same {}; }
let Local = class {}; var Legacy = class {};
holder.value = class Assigned {}; consume(class {});
const Wrapped = (class {}), Conditional = flag ? class {} : class {};
const { defaulted = class {} } = object;
export default function () { return class {}; }
`);
  const { expressions, census } = check("scope.cjs", raw.subarray(0, raw.indexOf("export default")));
  assert.equal(expressions.length, 9);
  assert.equal(census.directIdentifierBindings, 3);
  const [same] = expressions;
  assert.equal(same.internalName.name, same.binding.name);
  assert.equal(same.binding.name, same.owner.name);
  assert.equal(new Set([same.internalName.span[0], same.binding.span[0], same.owner.span[0]]).size, 3);
  const last = check("anonymous.js", raw).expressions.at(-1);
  assert.equal(last.internalName, null);
  assert.equal(last.owner, null);
  assert.equal(last.binding, null);
});

test("the whole source is refused on malformed input, unsupported dialect or script module syntax", () => {
  for (const [path, raw] of [
    ["bad.js", Buffer.from("const prefix = class {}; const = ;")],
    ["bad.ts", Buffer.from("const prefix = class {};")],
    ["bad.jsx", Buffer.from([0xff])],
    ["bad.cjs", Buffer.from('import x from "pkg"; const prefix = class {};')],
    ["bad.cjs", Buffer.from("return class {};")],
    ["bad.js", Buffer.from("const prefix = class { field = await value; };")],
  ]) {
    assert.equal(projectClassExpressions(ts, path, raw).status, "source_refused");
    assert.equal(projectOxcClassExpressions(oxc, path, raw).status, "source_refused");
    assert.equal(compareSource(ts, oxc, candidate, path, raw).status, "source_refused");
  }
  assert.deepEqual(check("empty.jsx", Buffer.from("class Declaration {};")).expressions, []);
});

test("dropped occurrences, incorrect owners and conflated binding anchors fail comparison", () => {
  const raw = Buffer.from("function Outer() { const Bound = class Inner {}; return class {}; }");
  const reference = projectClassExpressions(ts, "anchors.js", raw);
  const second = projectOxcClassExpressions(oxc, "anchors.js", raw);
  for (const corrupt of [
    (value) => value.expressions.pop(),
    (value) => value.expressions.push(value.expressions[0]),
    (value) => value.expressions.reverse(),
    (value) => value.expressions[0].span[0]++,
    (value) => { value.expressions[0].internalName.span = value.expressions[0].binding.span; },
    (value) => { value.expressions[0].owner = null; },
    (value) => value.expressions[0].owner.span[0]++,
    (value) => value.census.expressions++,
  ]) {
    const broken = structuredClone(reference);
    corrupt(broken);
    assert.equal(compareProjections(reference, second, broken).status, "disagreement");
  }
  assert.equal(compareProjections(reference, second, { status: "source_refused" }).status, "disagreement");
});

test("a missing or substituted original population cannot qualify", () => {
  const substituted = [{ path: "fixture.jsx", raw: Buffer.from("const C = class {};") }];
  for (const originals of [[], substituted]) {
    assert.throws(() => compareOriginals(ts, oxc, null, "preact", originals), /Original source inventory differs/);
  }
  assert.throws(() => compareOriginals(ts, oxc, null, "preact", [...substituted, ...substituted]), /Duplicate source path/);
});
