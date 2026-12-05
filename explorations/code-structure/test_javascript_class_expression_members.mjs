import assert from "node:assert/strict";
import test from "node:test";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import { projectClassExpressionMembers } from "./collect_javascript_class_expression_members_oracle.mjs";
import { classifyNativeRun, compareOriginals, compareProjections, compareSource, projectOxcClassExpressionMembers } from "./compare_javascript_class_expression_members.mjs";

const ts = loadTypeScript(process.env.TYPESCRIPT_DIR);
const oxc = await loadOxc(process.env.OXC_DIR);
const candidate = process.env.JAVASCRIPT_PROBE;
assert.equal(process.version, "v24.18.0");
if (process.env.FDU_REQUIRE_NATIVE_CLASS_EXPRESSION_MEMBERS === "1") assert.ok(candidate, "Native candidate is required");

function check(filename, raw) {
  const result = compareSource(ts, oxc, candidate, filename, raw);
  assert.equal(result.status, candidate ? "exact" : "reference_exact", JSON.stringify(result));
  return result;
}

const source = String.raw`// café 🦀
const Bound = class \u0049nner {
  constructor() {} static constructor() {}
  get value() { return 0; } set value(next) {}
  #hidden = 0; [key]() {}
  field = class { nested() {} };
  static { const FromBlock = class Block { block() {} }; }
  ;;;
};
const Empty = class {};
class Declaration { excluded() {} }
`;

test("all carriers, key kinds and immediate lexical owners survive original UTF-8 byte mapping", () => {
  for (const ending of ["\n", "\r\n", "\r"]) for (const bom of ["", "\ufeff"]) {
    const raw = Buffer.from(bom + source.replaceAll("\n", ending));
    for (const suffix of ["js", "jsx", "mjs", "cjs"]) {
      const { expressions, census } = check(`fixture.${suffix}`, raw);
      assert.deepEqual(census, {
        expressions: 4, named: 2, members: 9, computedMembers: 1, staticMembers: 1,
        staticBlocks: 1, otherMembers: 0, zeroMemberExpressions: 1,
      });
      const text = (span) => raw.subarray(...span).toString();
      assert.equal(expressions[0].internalName.name, "Inner");
      assert.equal(text(expressions[0].internalName.span), String.raw`\u0049nner`);
      assert.equal(expressions[1].internalName, null);
      assert.equal(expressions[2].internalName.name, "Block");
      assert.deepEqual(expressions[3].members, []);
      assert.deepEqual(expressions[0].members.map(({ kind, name, static: stat, computed }) => [kind, name, stat, computed]), [
        ["constructor", "constructor", false, false], ["method", "constructor", true, false],
        ["getter", "value", false, false], ["setter", "value", false, false],
        ["field", "#hidden", false, false], ["method", "key", false, true],
        ["field", "field", false, false],
      ]);
      assert.ok(text(expressions[0].staticBlocks[0]).startsWith("static {"));
      for (const expression of expressions) {
        assert.ok(text(expression.span).startsWith("class"));
        for (const member of expression.members) {
          assert.equal(member.owner, expression.span[0]);
          assert.equal(text([member.start, member.end]), member.name);
        }
      }
    }
  }
});

test("anonymous wrapped, assigned, heritage and JSX carriers never acquire binding names", () => {
  const raw = Buffer.from(`const Wrapped = (class { wrap() {} });
object.value = class { assigned() {} };
class Decl extends (class { base() {} }) { excluded() {} }
const View = <Panel item={class { render() { return <div/>; } }}/>;
export default class Default { excluded() {} }
`);
  const { expressions, census } = check("fixture.jsx", raw);
  assert.equal(census.expressions, 4);
  assert.equal(census.named, 0);
  assert.equal(census.members, 4);
  assert.deepEqual(expressions.map(({ members }) => members.map(({ name }) => name)), [["wrap"], ["assigned"], ["base"], ["render"]]);
  assert.ok(expressions.every(({ internalName }) => internalName === null));
  const nested = check("nested.js", Buffer.from(
    "const C=class extends (class {base(){}}) { [class {key(){}}](){} };"
  ));
  assert.deepEqual(nested.expressions.map(({ members }) => members.map(({ name }) => name)),
    [["class {key(){}}"], ["base"], ["key"]]);
  for (const expression of nested.expressions) for (const member of expression.members) {
    assert.equal(member.owner, expression.span[0]);
  }
});

test("literal and computed key spellings remain source occurrences, including repeated keys", () => {
  const raw = Buffer.from(String.raw`const C = class {
    "constructor"() {} static constructor() {} ["constructor"]() {}
    "quoted"() {} 42() {} 7n = 1;
    [ /* before */ (key) /* after */ ]() {}
    [Symbol.iterator]() {} [\`template\`]() {}
    get same() {} set same(v) {} same() {}
  };`.replaceAll("\\`", "`"));
  const { expressions } = check("keys.js", raw);
  assert.deepEqual(expressions[0].members.map(({ kind, name }) => [kind, name]), [
    ["constructor", '"constructor"'], ["method", "constructor"], ["method", '"constructor"'],
    ["method", '"quoted"'], ["method", "42"], ["field", "7n"], ["method", "(key)"],
    ["method", "Symbol.iterator"], ["method", "`template`"], ["getter", "same"], ["setter", "same"], ["method", "same"],
  ]);
});

test("zero-expression files and static-only classes remain explicit", () => {
  const empty = check("empty.js", Buffer.alloc(0));
  assert.deepEqual(empty.expressions, []);
  assert.equal(empty.census.expressions, 0);
  const zero = check("zero.js", Buffer.from("class Decl { method() {} }; const ordinary = 1;"));
  assert.deepEqual(zero.expressions, []);
  assert.equal(zero.census.expressions, 0);
  const defaultDeclaration = check("default.js", Buffer.from("export default class { excluded() {} };"));
  assert.deepEqual(defaultDeclaration.expressions, []);
  const blocks = check("blocks.js", Buffer.from("consume(class { static {} });"));
  assert.equal(blocks.census.members, 0);
  assert.equal(blocks.census.staticBlocks, 1);
  assert.equal(blocks.census.zeroMemberExpressions, 1);
});

test("whole-source admission refuses a valid prefix, unsupported TSX, and invalid contextual regions", () => {
  for (const [filename, raw] of [
    ["bad.js", Buffer.from("const C=class { valid(){} }; const = ;")],
    ["bad.js", Buffer.from("const C=class { field = await value; };")],
    ["bad.cjs", Buffer.from("export const C=class { valid(){} };")],
    ["bad.tsx", Buffer.from("const C=class { valid(){} };")],
    ["bad.ts", Buffer.from("const C=class { valid(){} };")],
    ["bad.jsx", Buffer.from([0xff])],
    ["bad.js", Buffer.from("const C=class { static { return; } };")],
  ]) {
    assert.equal(projectClassExpressionMembers(ts, filename, raw).status, "source_refused");
    assert.equal(projectOxcClassExpressionMembers(oxc, filename, raw).status, "source_refused");
    assert.equal(compareSource(ts, oxc, candidate, filename, raw).status, "source_refused");
  }
});

test("omitted, duplicate, reordered, misowned and metadata-corrupt facts cannot qualify", () => {
  const raw = Buffer.from(source);
  const reference = projectClassExpressionMembers(ts, "a.js", raw);
  const second = projectOxcClassExpressionMembers(oxc, "a.js", raw);
  for (const corrupt of [
    (p) => p.expressions.pop(), (p) => p.expressions.push(p.expressions[0]), (p) => p.expressions.reverse(),
    (p) => p.expressions[0].members.pop(), (p) => p.expressions[0].members.push(p.expressions[0].members[0]),
    (p) => p.expressions[0].members.reverse(), (p) => p.expressions[0].members[0].owner++,
    (p) => p.expressions[0].members[0].start++, (p) => { p.expressions[0].members[0].computed = true; },
    (p) => { p.expressions[0].internalName = null; }, (p) => p.expressions[0].staticBlocks.pop(),
    (p) => p.census.members++, (p) => { p.expressions[0].members = []; },
  ]) {
    const broken = structuredClone(reference); corrupt(broken);
    assert.equal(compareProjections(reference, second, broken).status, "disagreement");
  }
  assert.equal(compareProjections(reference, second, { status: "source_refused" }).status, "disagreement");
  const unknown = structuredClone(reference);
  unknown.expressions[0].otherMembers.push([0, 1]);
  unknown.census.otherMembers++;
  assert.equal(compareProjections(unknown, structuredClone(unknown), structuredClone(unknown)).status, "unprojected_members");
  const refused = { status: "source_refused" };
  assert.equal(compareProjections(refused, refused, { ...refused, expressions: [] }).status, "disagreement");
});

test("transport errors and refused payloads remain failures rather than empty successes", () => {
  const valid = { status: 0, stdout: JSON.stringify({ expressions: [], census: {} }), stderr: "" };
  assert.equal(classifyNativeRun(valid).status, "projected");
  for (const stderr of ["source refused\n", "unsupported JSX context\n"]) {
    const refused = { status: "source_refused" };
    const native = classifyNativeRun({ status: 2, stdout: "", stderr });
    assert.deepEqual(native, { ...refused, stderr });
    assert.deepEqual(compareProjections(refused, refused, native), {
      ...refused, reference: refused, second: refused, native: { ...refused, stderr },
    });
    assert.equal(compareProjections(refused, refused, { ...native, expressions: [] }).status, "disagreement");
  }
  for (const run of [
    { ...valid, error: new Error("timeout") }, { ...valid, signal: "SIGABRT" },
    { ...valid, stderr: "unexpected warning" }, { ...valid, stdout: "{" },
    { ...valid, stdout: JSON.stringify({ expressions: [], census: {}, refusal: "bad" }) },
    { ...valid, status: 2 }, { status: 2, stdout: "", stderr: "" },
  ]) assert.notEqual(classifyNativeRun(run).status, "projected");
});

test("a missing, substituted or duplicate original population cannot qualify", () => {
  const fixture = [{ path: "a.jsx", raw: Buffer.from("const C=class { method(){} };") }];
  for (const originals of [[], fixture, [...fixture, ...fixture]]) {
    assert.throws(() => compareOriginals(ts, oxc, null, "preact", originals), /Original source inventory differs|Duplicate source path/);
  }
});
