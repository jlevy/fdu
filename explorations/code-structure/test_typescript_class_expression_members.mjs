import assert from "node:assert/strict";
import test from "node:test";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import { projectTypeScriptClassExpressionMembers } from "./collect_typescript_class_expression_members_oracle.mjs";
import { compareOriginals, compareSource } from "./compare_typescript_class_expression_members.mjs";
import { compareProjections } from "./compare_javascript_class_expression_members.mjs";

const ts = loadTypeScript(process.env.TYPESCRIPT_DIR);
const oxc = await loadOxc(process.env.OXC_DIR);
const candidate = process.env.JAVASCRIPT_PROBE;
assert.equal(process.version, "v24.18.0");
if (process.env.FDU_REQUIRE_NATIVE_TYPESCRIPT_CLASS_EXPRESSIONS === "1") assert.ok(candidate, "Native candidate is required");
function check(source, filename = "fixture.ts") {
  const result = compareSource(ts, oxc, candidate, filename, Buffer.from(source));
  assert.equal(result.status, candidate ? "exact" : "reference_exact", JSON.stringify(result));
  return result;
}

test("typed carriers preserve escaped names, immediate owners and original byte keys", () => {
  const source = String.raw`// café 🦀
const C = class \u0049nner<T> extends Base<T> implements Interface<T> {
  constructor(public x:T) {} static constructor() {}
  public field!:T; private method(arg:T):T { return arg; }
  get value():T { return this.field; } set value(x:T) {}
  #private = 0; [ /*before*/ (key as string) /*after*/ ]():void {}
  nested = class { inside():void {} };
  static { const C = class Block { block() {} }; }
  ;;;
}; const Empty = class {}; class Decl { excluded(){} }
`;
  for (const ending of ["\n", "\r\n", "\r"]) for (const bom of ["", "\ufeff"]) {
    const text = bom + source.replaceAll("\n", ending), raw = Buffer.from(text);
    for (const suffix of ["ts", "mts", "cts"]) {
      const { expressions, census } = check(text, `fixture.${suffix}`);
      assert.equal(census.expressions, 4); assert.equal(census.members, 11);
      assert.equal(census.staticBlocks, 1); assert.equal(census.zeroMemberExpressions, 1);
      assert.equal(expressions[0].internalName.name, "Inner");
      assert.equal(raw.subarray(...expressions[0].internalName.span).toString(), String.raw`\u0049nner`);
      assert.equal(expressions[0].members[1].kind, "method");
      assert.equal(expressions[0].members[7].name, "(key as string)");
      assert.ok(expressions.every(({ members }) => members.every((member) => !("async" in member))));
      for (const expression of expressions) for (const member of expression.members) {
        assert.equal(member.owner, expression.span[0]);
        assert.equal(raw.subarray(member.start, member.end).toString(), member.name);
      }
    }
  }
});

test("signatures, typed modifiers, auto-accessors and nested syntax remain written occurrences", () => {
  const { expressions } = check("const C=class<T>{ m(x:T):T; m(x:number):number; m(x:any){return x}; abstract missing():void; declare field:T; accessor value:T; };", "fixture.d.ts");
  assert.deepEqual(expressions[0].members.map(({ name }) => name), ["m", "m", "m", "missing", "field", "value"]);
  const nested = check("namespace N { const C=class extends (class{base(){}}) { [class{key(){}}](){return class{body(){}}} }; }");
  assert.deepEqual(nested.expressions.map(({ members }) => members.map(({ name }) => name)), [["class{key(){}}"], ["base"], ["key"], ["body"]]);
  assert.equal(check("const C=<Ctor>class{constructor(public value:number){}};").census.members, 1);
  assert.equal(check("declare const C=class{abstract method():void};", "ambient.d.ts").census.members, 1);
});

test("decorator and arbitrary computed key ranges remain AST source ranges", () => {
  const decorated = check("const C=@dec class{@dec method():void{}};");
  assert.equal(decorated.expressions[0].span[0], "const C=".length);
  const { expressions } = check('const C=class { "constructor"(){} static constructor(){} ["constructor"](){} 42(){} 7n=1; [Symbol.iterator](){ } [key<T>()]():void{} };');
  assert.deepEqual(expressions[0].members.map(({ kind, name }) => [kind, name]), [["constructor", '"constructor"'], ["method", "constructor"], ["method", '"constructor"'], ["method", "42"], ["field", "7n"], ["method", "Symbol.iterator"], ["method", "key<T>()"]]);
});

test("escaped generator constructor keys match TypeScript while Oxc refusal stays visible", () => {
  for (const key of [String.raw`\u0063onstructor`, String.raw`construc\u0074or`]) {
    for (const modifier of ["", "public "]) {
      const source = `const X=class { ${modifier}*${key}(){return class {child(){}}} };`;
      const result = compareSource(ts, oxc, candidate, "escaped.ts", Buffer.from(source));
      assert.equal(result.status, "disagreement");
      assert.equal(result.reference.status, "projected");
      assert.equal(result.second.status, "source_refused");
      const [outer, child] = result.reference.expressions;
      assert.equal(outer.members[0].kind, "method");
      assert.equal(outer.members[0].name, key);
      assert.equal(outer.members[0].start, source.indexOf(key));
      assert.equal(outer.members[0].end, source.indexOf(key) + key.length);
      assert.equal(outer.members[0].owner, outer.span[0]);
      assert.equal(child.members[0].owner, child.span[0]);
      if (candidate) assert.deepEqual(result.native, result.reference, source);
    }
  }
  const empty = compareSource(ts, oxc, candidate, "empty-generator.ts",
    Buffer.from(String.raw`const X=class { *construc\u0074or(){} };`));
  assert.equal(empty.reference.expressions[0].members[0].kind, "method");
  assert.equal(empty.second.status, "source_refused");
  if (candidate) assert.deepEqual(empty.native, empty.reference);
  const ordinary = check(String.raw`const C=class { constructor(){} "constructor"(){} static constructor(){} ["constructor"](){} static *\u0063onstructor(){} *["constructor"](){} };`);
  assert.deepEqual(ordinary.expressions[0].members.map(({ kind }) => kind),
    ["constructor", "constructor", "method", "method", "method", "method"]);
});

test("unsupported index signatures retain ranges and prevent a complete-member claim", () => {
  const result = compareSource(ts, oxc, candidate, "fixture.ts", Buffer.from("const C=class{[key:string]:number; field=0; static{};};"));
  assert.equal(result.status, "unprojected_members", JSON.stringify(result));
  assert.equal(result.reference.census.otherMembers, 1);
  assert.equal(result.reference.census.members, 1);
  assert.equal(result.reference.census.staticBlocks, 1);
});

test("whole-file refusal has no valid prefix, no TSX expansion and no invalid UTF-8 replacement", () => {
  for (const [filename, raw] of [
    ["a.ts", Buffer.from("const C=class{valid(){}}; const =;")],
    ["a.ts", Buffer.from("const C=class{valid(){}}; const x=<div/>;")],
    ["a.tsx", Buffer.from("const C=class{valid(){}};")],
    ["a.js", Buffer.from("const C=class{valid(){}};")],
    ["a.ts", Buffer.from([0xff])],
  ]) assert.equal(compareSource(ts, oxc, candidate, filename, raw).status, "source_refused");
});

test("compiler-profile admission differences remain visible instead of pruning the source", () => {
  const raw = Buffer.from("async function f(){return class{field=await value;};}");
  assert.equal(projectTypeScriptClassExpressionMembers(ts, "boundary.ts", raw).status, "projected");
  assert.equal(compareSource(ts, oxc, candidate, "boundary.ts", raw).status, "disagreement");
});

test("empty carriers and declarations cannot vacuously qualify the positive inventory", () => {
  const projection = projectTypeScriptClassExpressionMembers(ts, "a.ts", Buffer.from("const C=class{}; class Decl{excluded(){}}"));
  assert.equal(projection.census.expressions, 1);
  const omitted = structuredClone(projection); omitted.expressions = [];
  assert.equal(compareProjections(projection, projection, omitted).status, "disagreement");
  assert.throws(() => compareOriginals(ts, oxc, null, "typescript-class-expressions", [{ path: "a.ts", raw: Buffer.from("const C=class{}") }]), /inventory differs/);
  assert.throws(() => compareOriginals(ts, oxc, null, "typescript-class-expressions", [{ path: "a.tsx", raw: Buffer.from("const C=class{}") }]), /No TSX/);
});

test("full records reject changed kind, key, flags, range, owner and census", () => {
  const reference = projectTypeScriptClassExpressionMembers(ts, "a.ts", Buffer.from("const C=class Named{static [key]():void{}}"));
  for (const mutate of [
    (value) => { value.expressions[0].members[0].kind = "field"; },
    (value) => { value.expressions[0].members[0].name = "other"; },
    (value) => { value.expressions[0].members[0].static = false; },
    (value) => { value.expressions[0].members[0].computed = false; },
    (value) => { value.expressions[0].members[0].start++; },
    (value) => { value.expressions[0].members[0].end++; },
    (value) => { value.expressions[0].members[0].owner++; },
    (value) => { value.expressions[0].span[0]++; },
    (value) => { value.expressions[0].internalName.span[1]++; },
    (value) => { value.expressions[0].internalName.name = "Other"; },
    (value) => { value.census.members++; },
  ]) {
    const forged = structuredClone(reference); mutate(forged);
    assert.equal(compareProjections(reference, reference, forged).status, "disagreement");
    assert.equal(compareProjections(reference, forged, reference).status, "disagreement");
  }
});
