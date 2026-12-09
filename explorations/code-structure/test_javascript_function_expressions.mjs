import assert from "node:assert/strict";
import test from "node:test";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import { projectFunctionExpressions } from "./collect_javascript_function_expression_oracle.mjs";
import { compareOriginals, compareProjections, compareSource, projectOxcFunctionExpressions } from "./compare_javascript_function_expressions.mjs";

const ts = loadTypeScript(process.env.TYPESCRIPT_DIR);
const oxc = await loadOxc(process.env.OXC_DIR);
const candidate = process.env.JAVASCRIPT_PROBE;
assert.equal(process.version, "v24.18.0");

function check(path, raw) {
  const result = compareSource(ts, oxc, candidate, path, raw);
  assert.equal(result.status, candidate ? "exact" : "reference_exact", JSON.stringify(result));
  return result;
}

test("function projection parses once without measuring discarded arrow records", () => {
  const arrowCount = 512;
  const source = Array.from({ length: arrowCount }, (_, index) => `const a${index}=()=>1;`).join("\n")
    + "\nconst f=function Named(){};";
  const raw = Buffer.from(source);
  let tsParses = 0, oxcParses = 0;
  const countedTs = { ...ts, createSourceFile(...args) { tsParses++; return ts.createSourceFile(...args); } };
  const countedOxc = { parseSync(...args) {
    oxcParses++;
    assert.deepEqual(args[2], { preserveParens: true, lang: "jsx", sourceType: "module", showSemanticErrors: true });
    return oxc.parseSync(...args);
  } };
  const projectors = [
    () => projectFunctionExpressions(countedTs, "many-arrows.js", raw),
    () => projectOxcFunctionExpressions(countedOxc, "many-arrows.js", raw),
  ];
  const projections = projectors.map((project) => {
    let charactersMeasured = 0;
    const byteLength = Buffer.byteLength;
    Buffer.byteLength = (value, ...args) => {
      charactersMeasured += value.length;
      return byteLength(value, ...args);
    };
    let result;
    try { result = project(); }
    finally { Buffer.byteLength = byteLength; }
    assert.equal(result.expressions.length, 1);
    assert.equal(result.census.arrows, arrowCount);
    assert.ok(charactersMeasured <= source.length, "span conversion must not repeatedly measure source prefixes");
    return result;
  });
  assert.deepEqual(projections[0], projections[1]);
  assert.equal(tsParses, 1);
  assert.equal(oxcParses, 1);
});

test("written expressions retain keyword/body/name/binding/owner anchors across dialects and line endings", () => {
  const original = String.raw`// café 🦀
const Expr = function \u004eamed(x = function InnerDefault(){}) { return function* Nested(){}; };
let Async = async /* function decoy 🦀 */ function(a) { await a; };
var Gen = function /*gap*/ * NamedGen() { yield 1; };
const Both = async /*gap*/ function /*gap*/ * BothName(){yield await 1;};
function Owner(arg = function Param(){}) {
  const Same = function Same(){return function(){};};
  const Wrapped = (function Wrapped(){});
  const obj={method(){}, async function(){}, *function(){}, get function(){return 1;}, set function(v){}, [function key(){}](){}, property: function Property(){}};
  class Decl extends (function Heritage(){}) {
    field = function Field(){};
    [function Key(){}]() { return function Value(){}; }
    static { const Local = function Named(){ }; }
  }
  return <Panel render={function View(){ return <div/>; }}/>;
}
export default (function DefaultExpression(){});
`;
  const names = ["Named", "InnerDefault", "Nested", null, "NamedGen", "BothName", "Param", "Same", null,
    "Wrapped", "key", "Property", "Heritage", "Field", "Key", "Value", "Named", "View", "DefaultExpression"];
  const owners = [null, null, null, null, null, null, "Owner", "Owner", "Owner", "Owner", "Owner", "Owner",
    "Decl", "Decl", "Decl", "Decl", "Decl", "Owner", null];
  for (const ending of ["\n", "\r\n", "\r"]) for (const bom of ["", "\ufeff"]) {
    for (const extension of ["js", "jsx", "mjs", "cjs"]) {
      const source = extension === "cjs" ? original.replace("export default ", "") : original;
      const raw = Buffer.from(bom + source.replaceAll("\n", ending));
      const { expressions, census } = check(`control.${extension}`, raw);
      const text = (span) => raw.subarray(...span).toString();
      assert.deepEqual(expressions.map(({ internalName }) => internalName?.name ?? null), names);
      assert.deepEqual(expressions.map(({ owner }) => owner?.name ?? null), owners);
      assert.deepEqual(census, { expressions: 19, named: 17, async: 2, generator: 3, asyncGenerator: 1,
        directIdentifierBindings: 6, withOwner: 12, excludedMethodFunctions: 7, arrows: 0 });
      assert.equal(text(expressions[0].internalName.span), String.raw`\u004eamed`);
      assert.equal(text(expressions[9].span), "function Wrapped(){}");
      assert.equal(text(expressions[3].span), "async /* function decoy 🦀 */ function(a) { await a; }");
      assert.deepEqual(expressions.filter(({ binding }) => binding).map(({ binding }) => [binding.kind, binding.name]),
        [["const", "Expr"], ["let", "Async"], ["var", "Gen"], ["const", "Both"], ["const", "Same"], ["const", "Local"]]);
      for (const expression of expressions) {
        assert.equal(text(expression.functionKeywordSpan), "function");
        assert.ok(text(expression.bodySpan).startsWith("{") && text(expression.bodySpan).endsWith("}"));
        assert.ok(expression.span[0] <= expression.functionKeywordSpan[0]);
        assert.ok(expression.functionKeywordSpan[1] <= expression.bodySpan[0]);
        assert.equal(expression.span[1], expression.bodySpan[1]);
      }
    }
  }
});

test("AST distinctions survive unusual keywords, newlines, wrappers, method names and JSX", () => {
  for (const [source, names, bindings, methods, arrows] of [
    ["const f = async\nfunction Declared(){}", [], 0, 0, 0],
    ["const f = async/*\n*/function Declared(){}", [], 0, 0, 0],
    ["const f = function\n* /* gap */ async(){yield 1;};", ["async"], 1, 0, 0],
    ["const f = async\ufeff/*first*//* function decoy */\u2000function Named(){};", ["Named"], 1, 0, 0],
    ["new function Constructed(){}; const {x = function Defaulted(){}} = obj; for(let F=function For(){};false;){}", ["Constructed", "Defaulted", "For"], 1, 0, 0],
    ["using Resource = function Disposable(){};", ["Disposable"], 0, 0, 0],
    ["export default function(){return function Inside(){};}", ["Inside"], 0, 0, 0],
    ["const obj={function(){},async function(){},*function(){},get function(){},set function(v){},value:function async(){}};", ["async"], 0, 5, 0],
    ["const x=<Panel render={function Render(){}}>{function Child(){}}</Panel>;", ["Render", "Child"], 0, 0, 0],
    ["function Owner(){const arrow=()=>function Inner(){};const obj={method(){return 'function () {}';}};}", ["Inner"], 0, 1, 1],
  ]) {
    const { expressions, census } = check("unusual.jsx", Buffer.from(source));
    assert.deepEqual(expressions.map(({ internalName }) => internalName?.name ?? null), names);
    assert.equal(census.directIdentifierBindings, bindings);
    assert.equal(census.excludedMethodFunctions, methods);
    assert.equal(census.arrows, arrows);
  }
});

test("identical spellings have distinct anchors and corrupted records cannot agree", () => {
  const raw = Buffer.from("function Same(){ const Same = function Same(){}; return function(){}; }");
  const reference = projectFunctionExpressions(ts, "same.js", raw);
  const second = projectOxcFunctionExpressions(oxc, "same.js", raw);
  const first = check("same.js", raw).expressions[0];
  assert.deepEqual([first.owner.span, first.binding.span, first.internalName.span], [[9, 13], [23, 27], [39, 43]]);
  for (const corrupt of [
    (value) => value.expressions.pop(),
    (value) => value.expressions.push(value.expressions[0]),
    (value) => value.expressions.reverse(),
    (value) => value.expressions[0].span[0]++,
    (value) => value.expressions[0].bodySpan[0]++,
    (value) => value.expressions[0].functionKeywordSpan[0]++,
    (value) => { value.expressions[0].internalName.span = value.expressions[0].binding.span; },
    (value) => { value.expressions[0].owner = null; },
    (value) => { value.expressions[0].async = true; },
    (value) => { value.expressions[0].generator = true; },
    (value) => value.census.excludedMethodFunctions++,
  ]) {
    const broken = structuredClone(reference);
    corrupt(broken);
    assert.equal(compareProjections(reference, second, broken).status, "disagreement");
  }
});

test("whole-source refusal emits no qualified prefix and missing original populations fail closed", () => {
  for (const [path, raw] of [
    ["bad.js", Buffer.from("const prefix=function(){}; const = ;")],
    ["bad.ts", Buffer.from("const prefix=function(){};")],
    ["bad.jsx", Buffer.from([0xff])],
    ["bad.cjs", Buffer.from("export default function(){};")],
    ["bad.js", Buffer.from("const f=async\nfunction(){};")],
    ["bad.js", Buffer.from("const f=function(){await 1;};")],
    ["bad.js", Buffer.from("const f=function(){yield 1;};")],
  ]) {
    assert.equal(projectFunctionExpressions(ts, path, raw).status, "source_refused");
    assert.equal(projectOxcFunctionExpressions(oxc, path, raw).status, "source_refused");
    assert.equal(compareSource(ts, oxc, candidate, path, raw).status, "source_refused");
  }
  assert.deepEqual(check("empty.js", Buffer.from("function Declaration(){}; const arrow=()=>1;")).expressions, []);
  const substituted = [{ path: "fixture.jsx", raw: Buffer.from("const f=function(){};") }];
  for (const originals of [[], substituted]) {
    assert.throws(() => compareOriginals(ts, oxc, null, "preact", originals), /Original source inventory differs/);
  }
  assert.throws(() => compareOriginals(ts, oxc, null, "preact", [...substituted, ...substituted]), /Duplicate source path/);
});
