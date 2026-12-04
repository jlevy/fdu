// TYPESCRIPT_DIR=... OXC_DIR=... node --test explorations/code-structure/test_compare_typescript_heritage.mjs
import assert from "node:assert/strict";
import test from "node:test";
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
