import assert from "node:assert/strict";
import test from "node:test";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import { projectClassExpressionMembers } from "./collect_javascript_class_expression_members_oracle.mjs";
import { compareOriginals, compareProjections, compareSource, projectOxcClassExpressionMembers } from "./compare_javascript_class_expression_members.mjs";

const ts = loadTypeScript(process.env.TYPESCRIPT_DIR);
const oxc = await loadOxc(process.env.OXC_DIR);
const candidate = process.env.JAVASCRIPT_PROBE;
const options = { includeMethodAsync: true };
assert.equal(process.version, "v24.18.0");
if (process.env.FDU_REQUIRE_NATIVE_CLASS_EXPRESSION_ASYNC === "1") assert.ok(candidate, "Native candidate is required");

function check(filename, raw) {
  const result = compareSource(ts, oxc, candidate, filename, raw, options);
  assert.equal(result.status, candidate ? "exact" : "reference_exact", JSON.stringify(result));
  return result;
}

test("authored async differs from a method named async and an async field initializer", () => {
  const raw = Buffer.from("const C=class { async run(){} async(){} field=async()=>{}; get value(){} };");
  const { expressions, census } = check("async.js", raw);
  assert.equal(census.methods, 2);
  assert.equal(census.asyncMethods, 1);
  assert.deepEqual(expressions[0].members.map(({ name, async: flag }) => [name, flag]), [
    ["run", true], ["async", false], ["field", undefined], ["value", undefined],
  ]);
});


test("async belongs to each authored method across private, static, computed and escaped keys", () => {
  const source = String.raw`// café 🦀
const C=class Named {
  constructor(){} static async constructor(){}
  async #hidden(){} async [ /* before */ (key) /* after */ ](){}
  async /* gap */ \u0072un(){} "async"(){} \u0061sync(){}
  async
  separated(){}
  field=async function(){}; arrow=async()=>{};
  get value(){} set value(next){}
};`;
  for (const ending of ["\n", "\r\n", "\r"]) for (const bom of ["", "\ufeff"]) {
    const raw = Buffer.from(bom + source.replaceAll("\n", ending));
    for (const extension of ["js", "jsx", "mjs", "cjs"]) {
      const result = check(`keys.${extension}`, raw);
      assert.equal(result.census.methods, 7);
      assert.equal(result.census.asyncMethods, 4);
      assert.deepEqual(result.expressions[0].members.map(({ name, async: flag }) => [name, flag]), [
        ["constructor", undefined], ["constructor", true], ["#hidden", true], ["(key)", true],
        [String.raw`\u0072un`, true], ['"async"', false], [String.raw`\u0061sync`, false],
        ["async", undefined], ["separated", false], ["field", undefined], ["arrow", undefined],
        ["value", undefined], ["value", undefined],
      ]);
      for (const expression of result.expressions) for (const member of expression.members) {
        assert.equal(raw.subarray(member.start, member.end).toString(), member.name);
        assert.equal(member.owner, expression.span[0]);
        assert.equal(Object.hasOwn(member, "async"), member.kind === "method");
        assert.equal(Object.hasOwn(member, "generator"), false);
      }
    }
  }
});

test("nested, heritage, computed-key and JSX carriers retain immediate owners without inheriting async", () => {
  const source = `async function scope() {
    return class extends (class { async base(){} }) {
      async outer(){ return class { inner(){} }; }
      [await key](){} async [await other](){}
      [class { async key(){} }](){}
      field=class { async fieldMethod(){} };
      static { const C=class { async blockMethod(){} }; }
    };
  }
  const View=<Panel item={class { async render(){ return <div/>; } }}/ >;
  class Decl { async excluded(){} }
  export default class { async excluded(){} }`;
  const { expressions, census } = check("nested.jsx", Buffer.from(source));
  assert.equal(census.expressions, 7);
  assert.equal(census.methods, 10);
  assert.equal(census.asyncMethods, 7);
  assert.deepEqual(expressions.map(({ members }) => members.filter(({ kind }) => kind === "method").map(({ name, async: flag }) => [name, flag])), [
    [["outer", true], ["await key", false], ["await other", true], ["class { async key(){} }", false]],
    [["base", true]], [["inner", false]], [["key", true]], [["fieldMethod", true]], [["blockMethod", true]], [["render", true]],
  ]);
  for (const expression of expressions) for (const member of expression.members) assert.equal(member.owner, expression.span[0]);
});

test("false and zero counts are explicit while the previous member mode has no async facet", () => {
  for (const source of ["", "class Decl{async method(){}}", "consume(class{static{}})", "const C=class{ordinary(){}}"] ) {
    const raw = Buffer.from(source);
    const extra = check("zero.js", raw);
    assert.equal(extra.census.asyncMethods, 0);
    assert.equal(extra.census.methods, source.includes("ordinary") ? 1 : 0);
    const previous = compareSource(ts, oxc, candidate, "zero.js", raw);
    assert.equal(previous.status, candidate ? "exact" : "reference_exact");
    assert.equal(Object.hasOwn(previous.census, "methods"), false);
    const stripped = structuredClone(extra);
    delete stripped.census.methods; delete stripped.census.asyncMethods;
    for (const expression of stripped.expressions) for (const member of expression.members) delete member.async;
    assert.deepEqual(stripped, previous);
  }
});

test("invalid suffixes and await in parameters, fields, static blocks and ordinary methods refuse the whole source", () => {
  const prefix = "const Good=class{async before(){}};";
  for (const [filename, suffix] of [
    ["bad.js", "const = ;"], ["bad.js", "const C=class{async method(value=await x){}};"],
    ["bad.js", "const C=class{field=await x;};"], ["bad.js", "const C=class{ordinary(){await x;}};"],
    ["bad.js", "async function outer(){return class{static{await x;}}}"],
    ["bad.js", "const f=async(value=class{[await x](){}})=>value;"],
    ["bad.cjs", "export const x=1;"], ["bad.tsx", ""], ["bad.ts", ""],
  ]) {
    const raw = Buffer.from(prefix + suffix);
    const result = compareSource(ts, oxc, candidate, filename, raw, options);
    assert.equal(result.status, "source_refused", JSON.stringify(result));
    if (candidate) {
      assert.equal(typeof result.native.stderr, "string");
      assert.ok(result.native.stderr.trim());
      assert.equal(Object.hasOwn(result.native, "expressions"), false);
    }
  }
  assert.equal(compareSource(ts, oxc, candidate, "bad.jsx", Buffer.from([0xff]), options).status, "source_refused");
});

test("missing, mistyped, misplaced and inverted async facts or counters cannot qualify", () => {
  const raw = Buffer.from("const C=class{async yes(){} no(){} field=async()=>{};};");
  const reference = projectClassExpressionMembers(ts, "flags.js", raw, options);
  const second = projectOxcClassExpressionMembers(oxc, "flags.js", raw, options);
  for (const corrupt of [
    (p) => { delete p.expressions[0].members[0].async; },
    (p) => { p.expressions[0].members[0].async = false; },
    (p) => { p.expressions[0].members[1].async = true; },
    (p) => { p.expressions[0].members[0].async = "true"; },
    (p) => { p.expressions[0].members[0].async = null; },
    (p) => { p.expressions[0].members[2].async = true; },
    (p) => p.census.methods++, (p) => p.census.asyncMethods++,
    (p) => { delete p.census.asyncMethods; },
    (p) => { p.expressions[0].members[0].generator = false; },
  ]) {
    const broken = structuredClone(reference); corrupt(broken);
    assert.equal(compareProjections(reference, second, broken).status, "disagreement");
  }
});

test("the async mode still requires the exact frozen original population", () => {
  const file = { path: "a.js", raw: Buffer.from("const C=class{async method(){}};") };
  for (const originals of [[], [file], [file, file]]) {
    assert.throws(() => compareOriginals(ts, oxc, null, "preact", originals, options), /Original source inventory differs|Duplicate source path/);
  }
});
