// TYPESCRIPT_DIR=... OXC_DIR=... node --test explorations/code-structure/test_compare_typescript_heritage.mjs
import assert from "node:assert/strict";
import test from "node:test";
import { Script } from "node:vm";
import { loadTypeScript, projectHeritage } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc, projectOxcHeritage } from "./compare_typescript_heritage.mjs";

const ts = loadTypeScript(process.env.TYPESCRIPT_DIR);
const oxc = await loadOxc(process.env.OXC_DIR);
const filename = "heritage.tsx";

test("written references, nested owners, and top-level type arguments use the original bytes", () => {
  const source = String.raw`// 🦀 UTF-16 compiler coordinates differ from UTF-8.
@decorate
export class OuterShape extends Lib /* dot */.\u0042ase<Wrap<Item>, "𐐀"> /* clause */ implements Contract, Names.Second<void> {}
interface InterfaceOwner extends One, Ns.Other<Map<A, B>> {}
class DynamicMixin extends factory<Inner>(Base) {}
class IndexedOwner extends ParentMap['slot'] {}
class OptionalOwner extends Lib?.Fallback<number> {}
class NullOwner extends null {}
class GroupedOwner extends (GroupedBase)<Q> {}
class GenericCallableOwner extends CallableBase<(<T,>(value: T) => T)> {}
class EnclosingOwner extends (function () { class NestedOwner extends Lib.More<Unique> {} return NestedOwner; })() {}
class JsxOwner extends adapt(<aside />) {}
const value = class ExpressionName extends NamedExprTarget implements ExprOther {};
const anonymousExpression = class extends ExprAnonBase {};
export default class extends AnonymousTarget implements AnonymousOther {}
`.replace(/\n/gu, "\r\n");
  const raw = Buffer.from(source);
  const locate = (text, from = 0) => {
    const start = raw.indexOf(text, from);
    assert.ok(start >= 0, `Missing labelled spelling ${text}`);
    return { start, end: start + Buffer.byteLength(text), text };
  };
  const records = [
    ["class_extends", "OuterShape", String.raw`Lib /* dot */.\u0042ase<Wrap<Item>, "𐐀">`, "qualified_name",
      String.raw`Lib /* dot */.\u0042ase`, ["Wrap<Item>", '"𐐀"']],
    ["class_implements", "OuterShape", "Contract", "identifier"],
    ["class_implements", "OuterShape", "Names.Second<void>", "qualified_name", "Names.Second", ["void"]],
    ["interface_extends", "InterfaceOwner", "One", "identifier"],
    ["interface_extends", "InterfaceOwner", "Ns.Other<Map<A, B>>", "qualified_name", "Ns.Other", ["Map<A, B>"]],
    ["class_extends", "DynamicMixin", "factory<Inner>(Base)", "expression"],
    ["class_extends", "IndexedOwner", "ParentMap['slot']", "expression"],
    ["class_extends", "OptionalOwner", "Lib?.Fallback<number>", "expression", "Lib?.Fallback", ["number"]],
    ["class_extends", "NullOwner", "null", "expression"],
    ["class_extends", "GroupedOwner", "(GroupedBase)<Q>", "expression", "(GroupedBase)", ["Q"]],
    ["class_extends", "GenericCallableOwner", "CallableBase<(<T,>(value: T) => T)>", "identifier",
      "CallableBase", ["(<T,>(value: T) => T)"]],
    ["class_extends", "EnclosingOwner", "(function () { class NestedOwner extends Lib.More<Unique> {} return NestedOwner; })()", "expression"],
    ["class_extends", "NestedOwner", "Lib.More<Unique>", "qualified_name", "Lib.More", ["Unique"]],
    ["class_extends", "JsxOwner", "adapt(<aside />)", "expression"],
  ].map(([kind, owner, text, shape, reference = text, args = []]) => {
    const ownerStart = locate(owner).start;
    const { start, end } = locate(text, ownerStart);
    const referenceRange = locate(reference, start);
    return {
      kind, start, end, owner: ownerStart, reference: { shape, ...referenceRange },
      typeArguments: args.map((argument) => locate(argument, referenceRange.end)),
    };
  });
  const expected = {
    status: "accepted", diagnostics: [], heritage: records, excluded: { classExpression: 3, anonymousClass: 2 },
  };
  assert.deepEqual(projectHeritage(ts, filename, raw), expected);
  assert.deepEqual(projectOxcHeritage(oxc, filename, raw), expected);
});

test("invalid heritage refuses a valid prefix instead of projecting partial references", () => {
  const before = "class Valid extends First {} ";
  const cases = [
    "class Invalid extends A, B {}",
    "class Invalid extends A, /* omitted in ESTree */ B implements C {}",
    "class Invalid implements A extends B {}",
    "class Invalid extends A extends B {}",
    "class Invalid implements A implements B {}",
    "interface Invalid implements A {}",
    "interface Invalid extends A extends B {}",
    "interface Invalid extends make() {}",
    "interface Invalid extends this {}",
    'interface Invalid extends A["B"] {}',
    "class Invalid implements make() {}",
    "class Invalid extends A<> {}",
    "class Invalid extends A<Unknown,> {}",
    "class Invalid extends A<Wrap<Unknown,>> {}",
    "class Invalid extends wrap<Unknown,>(Base) {}",
    "class Invalid implements A<Unknown, /* trivia */ > {}",
    "interface Invalid extends A, {}",
  ].map((suffix) => [filename, Buffer.from(before + suffix)]);
  cases.push([filename, Buffer.from([0xff])], ["heritage.js", Buffer.from(before)]);
  for (const [label, raw] of cases) {
    for (const projected of [projectHeritage(ts, label, raw), projectOxcHeritage(oxc, label, raw)]) {
      assert.equal(projected.status, "native_rejected", raw.toString());
      assert.ok(projected.diagnostics.length);
      assert.deepEqual(projected.heritage, []);
    }
  }
});

test("written heritage preserves contextual references inside their lexical environments", () => {
  const cases = [
    ["class Host extends Parent { method() { class Leaf extends super.Base {} } }", ["Parent", "super.Base"]],
    ["class Host extends Parent { method() { () => { class Leaf extends super[Key] {} }; } }", ["Parent", "super[Key]"]],
    ["class Host extends Parent { constructor() { super(); class Leaf extends super.Base {} } }", ["Parent", "super.Base"]],
    ["class Host extends Parent { constructor() { class Leaf extends new.target {} } }", ["Parent", "new.target"]],
    ["class Host extends Parent { constructor() { class Leaf extends super() {} } }", ["Parent", "super()"]],
    ["const obj = { method() { class Leaf extends super.Base {} } };", ["super.Base"]],
    ["const obj = { get value() { class Leaf extends super.Base {} } };", ["super.Base"]],
    ["class Host extends Parent { static { class Leaf extends super.Base {} } }", ["Parent", "super.Base"]],
    ["class Host extends Parent { field = (() => { class Leaf extends super.Base {} })(); }", ["Parent", "super.Base"]],
    ["function host() { class Leaf extends new.target {} }", ["new.target"]],
    ["function host() { class Leaf extends new./* trivia */target {} }", ["new./* trivia */target"]],
    ["const host = function () { const f = () => { class Leaf extends new.target {} }; };", ["new.target"]],
    ["function host() { class Outer { [(() => { class Leaf extends new.target {} })()]() {} } }", ["new.target"]],
    ["function* host() { class Leaf extends (yield Parent) {} }", ["(yield Parent)"]],
    ["async function host() { class Leaf extends (await Parent) {} }", ["(await Parent)"]],
    ['class Leaf extends wrap("super.Base", /new.target/) {}', ['wrap("super.Base", /new.target/)']],
  ];
  // Parse these independent JavaScript controls without executing their source.
  for (const [source] of cases) assert.doesNotThrow(() => new Script(source), source);
  const typescriptOnly = [
    ["enum Values { A = (function () { class Leaf extends new.target {} return 1; })() }", ["new.target"]],
    ["namespace Library { function host() { class Leaf extends new.target {} } }", ["new.target"]],
  ];
  for (const [source, references] of [...cases, ...typescriptOnly]) {
    const raw = Buffer.from(source);
    const expected = projectHeritage(ts, filename, raw);
    assert.equal(expected.status, "accepted", source);
    assert.deepEqual(expected.heritage.map(({ reference }) => reference.text), references, source);
    assert.deepEqual(projectOxcHeritage(oxc, filename, raw), expected, source);
  }
});

test("contextually invalid heritage and suppression comments cannot produce partial facts", () => {
  const standard = [
    "class Invalid extends super.Base {}",
    "class Invalid extends new.target {}",
    String.raw`function f() { class Invalid extends new.\u0074arget {} }`,
    "function f() { class Invalid extends new.other {} }",
    "const f = () => { class Invalid extends new.target {} };",
    "const f = () => { class Invalid extends super.Base {} };",
    "class Host extends Parent { method() { function f() { class Invalid extends super.Base {} } } }",
    "const obj = { method: function () { class Invalid extends super.Base {} } };",
    "class Host extends Parent { [(() => { class Invalid extends super.Base {} })()]() {} }",
    "class Host extends Parent { method() { class Invalid extends super() {} } }",
  ];
  for (const suffix of standard) assert.throws(() => new Script(suffix), SyntaxError, suffix);
  const typescriptOnly = [
    "class Host { method() { class Invalid extends super.Base {} } }",
    "function f() { class Host { method() { class Invalid extends new.target {} } } }",
    "function f() { class Host { field = class extends new.target {}; } }",
    "function f() { class Host { static { class Invalid extends new.target {} } } }",
    "function f() { enum Values { A = (() => { class Invalid extends new.target {} return 1; })() } }",
    "function f() { namespace Library { class Invalid extends new.target {} } }",
    "class Host extends Parent { constructor(value = class extends super.Base {}) { super(); } }",
    "class Host extends Parent { constructor() { () => { class Invalid extends super() {} }; } }",
    "class Host extends Parent { method(@dec(class extends super.Base {}) value: T) {} }",
    "class Host extends Parent { @dec(class extends super.Base {}) method() {} }",
    "const ignored = class extends super.Base {};",
    "export default class extends new.target {}",
    "class Invalid extends wrap(() => { class Nested extends new.target {} }) {}",
  ];
  const sources = [...standard, ...typescriptOnly].map((suffix) => `class Valid extends First {}\n${suffix}`);
  sources.push("// @ts-nocheck\nclass Valid extends First {}\n// @ts-ignore\nclass Invalid extends super.Base {}");
  for (const source of sources) {
    const raw = Buffer.from(source);
    for (const result of [projectHeritage(ts, filename, raw), projectOxcHeritage(oxc, filename, raw)]) {
      assert.equal(result.status, "native_rejected", source);
      assert.ok(result.diagnostics.length, source);
      assert.deepEqual(result.heritage, [], source);
      assert.deepEqual(result.excluded, {}, source);
    }
  }
});

test("private heritage names use the enclosing class environment and preserve original spelling", () => {
  const cases = [
    ["class Outer { method() { class Leaf extends value.#Base {} } #Base; }", "value.#Base"],
    ["class Outer { #Base; method() { class Leaf extends value.#Base { #Base; } } }", "value.#Base"],
    ["class Outer { #Base; method() { class Middle { method() { class Leaf extends value.#Base {} } } } }", "value.#Base"],
    ["class Outer { #Base; method() { class Leaf extends (#Base in value ? First : Second) {} } }", "(#Base in value ? First : Second)"],
    [String.raw`class Outer { #Base; method() { class Leaf extends value.#\u0042ase {} } }`, String.raw`value.#\u0042ase`],
    ["class Leaf extends wrap(class { #Base; read() { return this.#Base; } }) {}", "wrap(class { #Base; read() { return this.#Base; } })"],
  ];
  for (const [source, reference] of cases) {
    assert.doesNotThrow(() => new Script(source), source);
    const raw = Buffer.from(source);
    const expected = projectHeritage(ts, filename, raw);
    assert.equal(expected.status, "accepted", source);
    assert.deepEqual(expected.heritage.map(({ reference }) => reference.text), [reference], source);
    assert.deepEqual(projectOxcHeritage(oxc, filename, raw), expected, source);
  }

  const bad = [
    "class Leaf extends this.#Base {}",
    "class Leaf extends this.#Base { #Base; }",
    "class Outer { #Other; method() { class Leaf extends value.#Base {} } }",
    "class Outer extends First { #Base; method() { class Leaf extends super.#Base {} } }",
    "class Leaf extends (#Base in value ? First : Second) {}",
  ];
  for (const suffix of bad) {
    const source = `// @ts-nocheck\n// 🦀 ö UTF-8 offset control\nclass Accepted extends First {}\n${suffix}`;
    assert.throws(() => new Script(source), SyntaxError, source);
    const raw = Buffer.from(source);
    for (const result of [projectHeritage(ts, filename, raw), projectOxcHeritage(oxc, filename, raw)]) {
      assert.equal(result.status, "native_rejected", source);
      assert.ok(result.diagnostics.length, source);
      assert.deepEqual(result.heritage, [], source);
    }
  }

  const outOfScope = Buffer.from("const ignored = value.#Missing; class Outer { #Base; f() { class Leaf extends value.#Base {} } }");
  const accepted = projectHeritage(ts, filename, outOfScope);
  assert.equal(accepted.status, "accepted");
  assert.equal(accepted.heritage.length, 1);
  assert.deepEqual(projectOxcHeritage(oxc, filename, outOfScope), accepted);
});
