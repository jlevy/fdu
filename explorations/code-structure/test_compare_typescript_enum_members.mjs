import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import test from "node:test";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import { compareEnumMemberSources, projectNativeEnumMembers, projectOxcEnumMembers, projectTypeScriptEnumMembers } from "./compare_typescript_enum_members.mjs";

const ts = loadTypeScript(process.env.TYPESCRIPT_DIR);
const oxc = await loadOxc(process.env.OXC_DIR);
const nativeProbe = process.env.JAVASCRIPT_PROBE;
if (process.env.FDU_REQUIRE_NATIVE_ENUM_MEMBERS === "1") assert.ok(nativeProbe, "Native enum controls require JAVASCRIPT_PROBE");
const projectors = [projectTypeScriptEnumMembers.bind(null, ts), projectOxcEnumMembers.bind(null, oxc)];
if (nativeProbe) projectors.push(projectNativeEnumMembers.bind(null, nativeProbe));

function check(source, filename = "fixture.ts") {
  const raw = Buffer.from(source), reference = projectors[0](filename, raw);
  assert.equal(reference.status, "accepted", JSON.stringify(reference));
  for (const project of projectors.slice(1)) assert.deepEqual(project(filename, raw), reference, source);
  return reference.enumMembers;
}

test("enum keys and initializers preserve complete original UTF-8 ranges without commas", () => {
  const source = "\uFEFF// 🦀\r\nexport const enum \\u0045 {\r\n" +
    " /** doc */ \\u0041,\r\n Ω = (Missing + 1),\r\n 'quoted\\u006b' = '🦀',\r\n" +
    ' [ /* lead */ "computed" /* tail */ ] = (call()),\r\n' +
    " [`template`] = 0x10,\r\n default,\r\n}\r\n";
  const raw = Buffer.from(source), rows = check(source);
  const labels = [
    ["\\u0041", "identifier", "\\u0041", null],
    ["Ω = (Missing + 1)", "identifier", "Ω", "(Missing + 1)"],
    ["'quoted\\u006b' = '🦀'", "string", "'quoted\\u006b'", "'🦀'"],
    ['[ /* lead */ "computed" /* tail */ ] = (call())', "computed_string", '"computed"', "(call())"],
    ["[`template`] = 0x10", "computed_template", "`template`", "0x10"],
    ["default", "identifier", "default", null],
  ];
  assert.equal(rows.length, labels.length);
  let end = 0;
  for (const [index, [text, kind, key, initializer]] of labels.entries()) {
    const start = raw.indexOf(text, end);
    assert.ok(start >= end);
    end = start + Buffer.byteLength(text);
    const keyStart = raw.indexOf(key, start);
    const initializerStart = initializer ? start + Buffer.byteLength(text.slice(0, text.lastIndexOf(initializer))) : null;
    assert.deepEqual(rows[index], {
      owner: raw.indexOf("\\u0045"), index, span: [start, end],
      key: { kind, span: [keyStart, keyStart + Buffer.byteLength(key)], raw: key },
      initializerSpan: initializer ? [initializerStart, initializerStart + Buffer.byteLength(initializer)] : null,
    });
  }
});

test("repeated declarations, names and nested enum owners remain distinct occurrences", () => {
  const source = "enum E { A, A = Missing } enum E { B } namespace N { export enum E { C } } " +
    "function outer() { enum E { D } } enum Outer { F = (() => { enum Inner { G } return 1; })() }";
  for (const extension of ["ts", "tsx", "mts", "cts"]) {
    const rows = check(source, `fixture.${extension}`);
    assert.deepEqual(rows.map(({ key }) => key.raw), ["A", "A", "B", "C", "D", "F", "G"]);
    assert.deepEqual(rows.map(({ index }) => index), [0, 1, 0, 0, 0, 0, 0]);
    assert.equal(new Set(rows.map(({ owner }) => owner)).size, 6);
  }
  assert.equal(check("declare enum E { A, B = Missing } declare const enum F { C }", "ambient.d.ts").length, 3);
  assert.deepEqual(check("enum Empty {} interface I { x: T } const object = { key: 1 };"), []);
});

test("an enum is withheld when a later index parameter has a decorator", () => {
  const source = "enum Prior { A } class C { [first: string, @dec second: string]: T; }";
  for (const project of projectors) {
    const result = project("ordinary.ts", Buffer.from(source));
    assert.equal(result.status, "native_rejected");
    assert.deepEqual(result.enumMembers, []);
  }
});

test("the shared grammar gate applies before publishing enum rows", () => {
  const enumSource = "enum E { A }";
  for (const project of projectors) {
    for (const declaration of ["const uninitialized;", "const\nexport\n", "for (const item; ; ) {}"]) {
      const result = project("variables.ts", Buffer.from(`${declaration}
${enumSource}`));
      assert.equal(result.status, "native_rejected", JSON.stringify(result));
      assert.deepEqual(result.enumMembers, []);
    }
    for (const [filename, declaration] of [
      ["variables.d.ts", "const value: Missing;"],
      ["variables.ts", "for (const [item] of missing) {}"],
    ]) {
      const result = project(filename, Buffer.from(`${declaration} ${enumSource}`));
      assert.equal(result.status, "accepted", JSON.stringify(result));
      assert.equal(result.enumMembers.length, 1);
    }
  }
});

test("ambient resource declarations refuse before publishing enum members", () => {
  for (const [filename, source] of [
    ["ambient.ts", "declare using resource = missing;"],
    ["ambient.d.mts", "using resource = missing;"],
    ["ambient.cts", "declare namespace N { for (using value of missing) {} }"],
  ]) {
    for (const project of projectors) {
      const result = project(filename, Buffer.from(`enum E { A } ${source}`));
      assert.equal(result.status, "native_rejected", `${filename}: ${source}`);
      assert.deepEqual(result.enumMembers, []);
    }
  }
  assert.equal(check("declare namespace N { const using: Missing; } using resource = missing; enum E { A }").length, 1);
});

test("ambient initializers and implementations refuse before publishing enum members", () => {
  for (const [filename, declaration] of [
    ["ordinary.ts", "declare namespace N { var [value] = source; }"],
    ["named.d.ts", "const value: T = source;"],
    ["ordinary.ts", 'declare module "quoted" { export default function f() {} }'],
    ["named.d.mts", "class C { method() {} }"],
  ]) {
    for (const project of projectors) {
      const result = project(filename, Buffer.from(`enum E { A } ${declaration}`));
      assert.equal(result.status, "native_rejected", `${filename}: ${declaration}`);
      assert.deepEqual(result.enumMembers, []);
      assert.ok(result.diagnostics.length);
    }
  }
  assert.equal(check('enum E { A } declare module "quoted" { export default function f(): T; const [value] = source; }').length, 1);
  assert.equal(check("enum E { A } const value: T = source; export default function f() {}", ".d.ts").length, 1);
});

test("ambient class fields and generators refuse before publishing enum members", () => {
  for (const [filename, declaration] of [
    ["named.d.ts", "class C { readonly x: T = q; }"],
    ["ordinary.ts", "class C { declare x = 1; }"],
    ["named.d.cts", "const f = function* () {};"],
    ["ordinary.ts", "class C { *f(): T; }"],
  ]) {
    for (const project of projectors) {
      const result = project(filename, Buffer.from(`enum E { A } ${declaration}`));
      assert.equal(result.status, "native_rejected", `${filename}: ${declaration}`);
      assert.deepEqual(result.enumMembers, []);
      assert.ok(result.diagnostics.length);
    }
  }
  assert.equal(check("enum E { A } class C { readonly x = q; accessor y: T = q; }", "named.d.ts").length, 1);
  assert.equal(check("enum E { A } const f = function* () {};", ".d.ts").length, 1);
});

test("class member grammar refuses before publishing enum members", () => {
  for (const [filename, declaration] of [
    ["ordinary.ts", "abstract class C { abstract readonly x = q; }"],
    ["ordinary.ts", "abstract class C { abstract *f() {} }"],
    ["named.d.ts", "class C { field!: T; }"],
    ["ordinary.ts", "class C { static prototype: T; }"],
  ]) {
    for (const project of projectors) {
      const result = project(filename, Buffer.from(`enum E { A } ${declaration}`));
      assert.equal(result.status, "native_rejected", `${filename}: ${declaration}`);
      assert.deepEqual(result.enumMembers, []);
      assert.ok(result.diagnostics.length);
    }
  }
  assert.equal(check('enum E { A } class C { field!: T; static ["prototype"]: T; }').length, 1);
});

test("incompatible class modifiers refuse before publishing enum members", () => {
  for (const declaration of ["abstract class C { abstract static x: T; }",
    "abstract class C { private abstract f(): T; }", "abstract class C { abstract #x: T; }",
    "class C { declare f(): T; }", "class C { declare accessor x: T; }"]) {
    for (const project of projectors) {
      const result = project("ordinary.ts", Buffer.from(`enum E { A } ${declaration}`));
      assert.equal(result.status, "native_rejected", declaration);
      assert.deepEqual(result.enumMembers, []);
      assert.ok(result.diagnostics.length);
    }
  }
  assert.equal(check("enum E { A } abstract class C { protected abstract f(): T; abstract accessor #x: T; }").length, 1);
});

test("invalid variable definite assignments refuse before publishing enum members", () => {
  for (const declaration of ["declare let value!: T;", "let value! = q;", "let value!;"]) {
    for (const project of projectors) {
      const result = project("ordinary.ts", Buffer.from(`enum E { A } ${declaration}`));
      assert.equal(result.status, "native_rejected", declaration);
      assert.deepEqual(result.enumMembers, []);
    }
  }
  assert.equal(check("enum E { A } let value!: T;").length, 1);
});

test("invalid abstract-field and private-name modifiers refuse before publishing enum members", () => {
  for (const declaration of ["abstract class C { abstract async x: T; }",
    "abstract class C { public abstract accessor #x: T; }"]) {
    for (const project of projectors) {
      const result = project("ordinary.ts", Buffer.from(`enum E { A } ${declaration}`));
      assert.equal(result.status, "native_rejected", declaration);
      assert.deepEqual(result.enumMembers, []);
    }
  }
  assert.equal(check("enum E { A } abstract class C { abstract async: T; abstract accessor #x: T; }").length, 1);
});

test("invalid order and readonly method modifiers refuse before publishing enum members", () => {
  for (const declaration of ["abstract class C { override abstract f(): T; }", "abstract class C { accessor abstract x: T; }",
    "class C { readonly f(): T; }", "class C { readonly constructor(); }"]) {
    for (const project of projectors) {
      const result = project("ordinary.ts", Buffer.from(`enum E { A } ${declaration}`));
      assert.equal(result.status, "native_rejected", declaration);
      assert.deepEqual(result.enumMembers, []);
    }
  }
  assert.equal(check("enum E { A } abstract class C { abstract override f(): T; }").length, 1);
});

test("invalid class index signatures refuse before publishing enum members", () => {
  const prior = "enum E { A }";
  for (const member of ["[first: string, second: string]: T;", "[public key: string]: T;",
    "[key?: string]: T;", "[...key: string]: T;", "[key: string = value]: T;", "[key: string,]: T;",
    "[key: string];", "public [key: string]: T;", "readonly static [key: string]: T;"]) {
    for (const project of projectors) {
      const result = project("ordinary.ts", Buffer.from(`${prior} class C { ${member} }`));
      assert.equal(result.status, "native_rejected", member);
      assert.deepEqual(result.enumMembers, []);
    }
  }
  assert.equal(check(`${prior} class C { static readonly [constructor: string]: T; [public: string]: T; }`).length, 1);
});

test("formal rest commas refuse ordinary files before publishing enum members", () => {
  const source = "enum E { A } function f(...x: T[] /* separator */ ,): T;";
  for (const filename of ["ordinary.ts", ".d.ts"]) {
    for (const project of projectors) {
      const result = project(filename, Buffer.from(source));
      assert.equal(result.status, "native_rejected", filename);
      assert.deepEqual(result.enumMembers, []);
      assert.ok(result.diagnostics.length);
    }
  }
  assert.equal(check(source, "named.d.ts").length, 1);
});

test("invalid native constructor declarations refuse before publishing enum members", () => {
  for (const declaration of ["class C { declare constructor(); }", "abstract class C { abstract constructor(); }",
    "class C { constructor(): T {} }"]) {
    for (const project of projectors) {
      const result = project("ordinary.ts", Buffer.from(`enum E { A } ${declaration}`));
      assert.equal(result.status, "native_rejected", declaration);
      assert.deepEqual(result.enumMembers, []);
    }
  }
  assert.equal(check("enum E { A } declare class C { constructor(); }").length, 1);
});

test("constructor-name and method accessor grammar refuses before publishing enum members", () => {
  for (const declaration of ['class C { "constructor"<T>(); }', "class C { async constructor() {} }",
    "class C { *constructor() {} }", "class C { accessor m(): T; }"]) {
    for (const project of projectors) {
      const result = project("ordinary.ts", Buffer.from(`enum E { A } ${declaration}`));
      assert.equal(result.status, "native_rejected", declaration);
      assert.deepEqual(result.enumMembers, []);
    }
  }
  assert.equal(check('enum E { A } class C { static *constructor() {} ["constructor"]<T>(): T; }').length, 1);
});

test("rest parameter properties refuse before publishing enum members", () => {
  for (const project of projectors) {
    const result = project("ordinary.ts", Buffer.from("enum E { A } class C { constructor(public ...x: T[]) {} }"));
    assert.equal(result.status, "native_rejected");
    assert.deepEqual(result.enumMembers, []);
    assert.ok(result.diagnostics.length);
  }
  assert.equal(check("enum E { A } class C { constructor(public x: T, ...args: T[]) {} }").length, 1);
});

test("parameter decorators outside class methods refuse before publishing enum members", () => {
  for (const declaration of ["function f(@dec ...x:T[]) {}", "const f = function(@dec x:T) {};",
    "const o = { m(@dec x:T) {} };"]) {
    for (const project of projectors) {
      const result = project("ordinary.ts", Buffer.from(`enum E { A } ${declaration}`));
      assert.equal(result.status, "native_rejected", declaration);
      assert.deepEqual(result.enumMembers, []);
    }
  }
  assert.equal(check("enum E { A } class C { constructor(@dec public value:T) {} }").length, 1);
});

test("invalid explicit this and constructor properties refuse before publishing enum members", () => {
  for (const declaration of ["class C { m(@dec public value:T) {} }", "class C { set x(this:C,this:T) {} }",
    "class C { constructor(public {x}:T) {} }", "function f(value:T,this:C) {}"]) {
    for (const project of projectors) {
      const result = project("ordinary.ts", Buffer.from(`enum E { A } ${declaration}`));
      assert.equal(result.status, "native_rejected", declaration);
      assert.deepEqual(result.enumMembers, []);
    }
  }
  assert.equal(check("enum E { A } class C { constructor(@dec public value:T) {} m(this:C, v:T) {} }").length, 1);
});

test("optional and initialized rest parameters refuse before publishing enum members", () => {
  for (const params of ["...x?: T[]", "...x = []"]) {
    for (const project of projectors) {
      const result = project("ordinary.ts", Buffer.from(`enum E { A } function f(${params}) {}`));
      assert.equal(result.status, "native_rejected", params);
      assert.deepEqual(result.enumMembers, []);
    }
  }
  assert.equal(check("enum E { A } function f(...x: [value?: T]) {}").length, 1);
});

test("invalid class and object accessors refuse before publishing enum members", () => {
  for (const declaration of ["class C { get x(v: T) {} }", "class C { set x(v: T): void {} }",
    "const o = { set x(v?: T) {} };", "class C { accessor x?: T; }"]) {
    for (const project of projectors) {
      const result = project("ordinary.ts", Buffer.from(`enum E { A } ${declaration}`));
      assert.equal(result.status, "native_rejected", declaration);
      assert.deepEqual(result.enumMembers, []);
    }
  }
  assert.equal(check("enum E { A } class C { get x(this: C) { return 1; } set x(this: C, v: T) {} }").length, 1);
});

test("inherited native declaration grammar refuses before publishing enum members", () => {
  for (const [filename, declaration] of [
    ["ordinary.ts", "@dec abstract declare class C {}"],
    ["ordinary.ts", "abstract declare class {}"],
    ["ordinary.ts", "export default @dec declare class C {}"],
    ["ordinary.ts", "declare @dec class C {}"],
    ["ordinary.ts", 'module "external" {}'],
    ["ordinary.cts", "await using resource = missing;"],
    ["ordinary.ts", "function f() { await using resource = missing; }"],
    ["ordinary.ts", "namespace N { await using resource = missing; }"],
  ]) {
    for (const project of projectors) {
      const source = `interface I { get valid(): T; } enum E { A } ${declaration}`;
      const result = project(filename, Buffer.from(source));
      assert.equal(result.status, "native_rejected", `${filename}: ${declaration}`);
      assert.deepEqual(result.enumMembers, []);
    }
  }
  assert.equal(check("enum E { A } @dec declare abstract class C {} declare /*\n*/ @dec class D {}").length, 1);
  assert.equal(check('enum E { A } declare module "external" {}', "ordinary.ts").length, 1);
  assert.equal(check("enum E { A } declare abstract class {}").length, 1);
  assert.equal(check('enum E { A } declare abstract class implements Base<"abstract declare"> {}').length, 1);
  assert.equal(check("enum E { A } module Normal {} async function f() { await using x = y; }", "ordinary.cts").length, 1);
});

test("misplaced export and direct ambient statements refuse through the enum projection", () => {
  for (const [filename, source] of [
    ["ordinary.ts", "declare export class C {}"],
    ["ordinary.cts", "declare namespace N.Inner { call(); }"],
    ["ambient.d.mts", '"late";'],
  ]) {
    for (const project of projectors) {
      const result = project(filename, Buffer.from(`enum E { A } ${source}`));
      assert.equal(result.status, "native_rejected", `${filename}: ${source}`);
      assert.deepEqual(result.enumMembers, []);
      assert.ok(result.diagnostics.length);
    }
  }
  assert.equal(check('"one"; ""; enum E { A }', "ambient.d.mts").length, 1);
  assert.equal(check('enum E { A } declare module "external" { call(); }').length, 1);
});

test("namespace exports and bare filename declarations refuse before enum output", () => {
  for (const [filename, declaration] of [
    ["ordinary.ts", "namespace N { export = Alias; }"],
    ["ordinary.cts", "declare namespace N.Inner { export as namespace Global; }"],
    ["ambient.d.mts", 'namespace N { export {value} from "external"; }'],
    [".d.ts", "const value: Unknown;"],
    [".d.ts", "var [value]: Unknown;"],
    ["ordinary.ts", "namespace N { import type Alias = Other.Value; }"],
    ["ordinary.ts", 'declare module "outer" { declare module "inner" {} }'],
  ]) {
    for (const project of projectors) {
      const result = project(filename, Buffer.from(`enum E { A } ${declaration}`));
      assert.equal(result.status, "native_rejected", `${filename}: ${declaration}`);
      assert.deepEqual(result.enumMembers, []);
      assert.ok(result.diagnostics.length);
    }
  }
  assert.equal(check('enum E { A } declare module "quoted" { export = Alias; }').length, 1);
  assert.equal(check("enum E { A } const value: Unknown;", "ambient.d.ts").length, 1);
});

test("authored enum facts do not evaluate expressions or resolve merged and duplicate names", () => {
  assert.equal(check("const enum E { A = Missing, A = call(), B, '1' = 2, ['2'] = 3 } enum E { C } ").length, 6);
  assert.equal(check("interface I { get x(): T; set x(value: T); } enum E { A = ({ a: 1 }), B = [1, 2], C = (1, 2) }").length, 3);
  assert.equal(check("declare enum E { A = call() }", "ambient.d.ts").length, 1);
});

test("native enum declaration-name and modifier grammar is explicit without restricting member names", () => {
  for (const name of ["any", "unknown", "never", "number", "bigint", "boolean", "string", "symbol", "void", "object", "undefined", "str\\u0069ng"]) {
    const source = `enum Before { Good } enum ${name} { A }`;
    for (const project of projectors) {
      const result = project("bad.ts", Buffer.from(source));
      assert.equal(result.status, "native_rejected", source);
      assert.deepEqual(result.enumMembers, []);
      assert.ok(result.diagnostics.length);
    }
  }
  const source = "enum string { A }";
  assert.deepEqual(oxc.parseSync("native.ts", source, { astType: "ts" }).errors, []);
  assert.equal(projectOxcEnumMembers(oxc, "native.ts", Buffer.from(source)).diagnostics[0].code, "native_0159_projection_grammar");
  for (const source of ["declare export enum E { A }", "declare declare enum E { A }"]) {
    for (const project of projectors) assert.equal(project("bad.ts", Buffer.from(source)).status, "native_rejected");
  }
  assert.equal(check("export declare const enum E { string, number, undefined, default, true, null } enum await { yield }").length, 7);
});

test("malformed keys, declarations and tails refuse every enum row", () => {
  const members = ["1 = 2", "0x10 = 2", "1n = 2", "[1] = 2", "[name] = 2", "[('x')] = 2",
    "['x' + 'y'] = 2", "[`x${name}`] = 2", "`bare` = 2", "A: T", "A() {}", "...A", "#A", "@dec A",
    "A =", "A; B", "A B", "A\nB", "A,,B", "A?", "A!", "A = (1,)"];
  const sources = members.map((member) => `enum E { Good = 1, ${member} }`);
  for (const modifier of ["abstract", "readonly", "private", "protected", "public", "static", "async", "override"]) {
    sources.push(`enum Before { Good } ${modifier} enum E { A }`);
  }
  sources.push("enum E { Good } const broken = ;", "enum E { Good } interface I { nested: { readonly\nget x(): T; } }",
    "interface I { get valid(): T; } enum E { [bad] = 1 }", "enum E<T> { A }", "enum E extends Base { A }");
  for (const source of sources) for (const project of projectors) {
    const result = project("bad.ts", Buffer.from(source));
    assert.equal(result.status, "native_rejected", `${source}: ${JSON.stringify(result)}`);
    assert.deepEqual(result.enumMembers, []);
    assert.ok(result.diagnostics.length);
  }
  for (const project of projectors) for (const [filename, raw] of [["bad.ts", Buffer.from([0xff])], ["bad.js", Buffer.from("enum E { A }")]]) {
    assert.equal(project(filename, raw).status, "native_rejected");
    assert.deepEqual(project(filename, raw).enumMembers, []);
  }
});

const hash = (value) => createHash("sha256").update(value).digest("hex");
const inventory = (sources) => hash(sources.map(({ source, raw }) => `${JSON.stringify(source)}\t${hash(raw)}\n`).join(""));

test("exact comparison detects dropped, duplicated, reordered and changed occurrences and zero-file admission", () => {
  const sources = [{ source: "a.ts", raw: Buffer.from("enum E { A, A = (Missing) } enum E { B }") },
    { source: "zero.tsx", raw: Buffer.from("interface I { get value(): T; }") }];
  const pin = inventory(sources), candidate = (name, raw) => projectOxcEnumMembers(oxc, name, raw);
  assert.deepEqual(compareEnumMemberSources(ts, sources, pin, candidate).summary, {
    files: 2, exactFiles: 2, filesWithMembers: 1, members: 3, withInitializers: 1, disagreements: 0,
    byKeyKind: { identifier: 3, string: 0, computed_string: 0, computed_template: 0 },
  });
  const mutations = [
    (rows) => rows.pop(), (rows) => rows.push(structuredClone(rows[0])), (rows) => rows.reverse(),
    (rows) => rows[0].owner++, (rows) => rows[0].index++, (rows) => rows[0].span[1]++,
    (rows) => { rows[0].key.kind = "string"; }, (rows) => { rows[0].key.raw = "wrong"; },
    (rows) => rows[0].key.span[0]++, (rows) => { rows[1].initializerSpan = null; },
    (rows) => rows[1].initializerSpan[0]++, (rows) => { rows[0].evaluatedValue = 0; },
  ];
  for (const mutate of mutations) {
    const result = compareEnumMemberSources(ts, sources, pin, (name, raw) => {
      const projected = candidate(name, raw);
      if (name === "a.ts") mutate(projected.enumMembers);
      return projected;
    });
    assert.equal(result.summary.disagreements, 1);
    assert.equal(result.summary.members, 3, "Candidate failure cannot shrink the reference denominator");
    assert.equal(result.summary.withInitializers, 1);
    assert.ok(result.files[0].disagreement);
    assert.deepEqual(result.files[1].enumMembers, []);
  }
  const rejected = () => ({ status: "native_rejected", diagnostics: [], enumMembers: [] });
  assert.equal(compareEnumMemberSources(ts, sources, pin, rejected).summary.disagreements, 2);
  const zero = sources.slice(1);
  assert.equal(compareEnumMemberSources(ts, zero, inventory(zero), candidate).summary.exactFiles, 1);
  const bad = [{ source: "bad.ts", raw: Buffer.from("enum E { 1 }") }];
  assert.equal(compareEnumMemberSources(ts, bad, inventory(bad), candidate).summary.disagreements, 1);
  assert.throws(() => compareEnumMemberSources(ts, sources.slice(0, 1), pin, candidate), /inventory differs/u);
  assert.throws(() => compareEnumMemberSources(ts, [], pin, candidate), /No TypeScript/u);
  assert.throws(() => compareEnumMemberSources(ts, [sources[0], sources[0]], pin, candidate), /Duplicate/u);
  assert.throws(() => compareEnumMemberSources(ts, [...sources].reverse(), pin, candidate), /sorted/u);
});

test("native refusal cannot emit a partial result or hide process failure", () => {
  const raw = Buffer.from("\uFEFFenum E { A }\r\n"), accepted = { status: "accepted", diagnostics: [], enumMembers: [] };
  const reply = (result) => projectNativeEnumMembers("probe", "source.tsx", raw, (command, args, options) => {
    assert.equal(command, "probe"); assert.deepEqual(args, ["--enum-members", "--stdin", "source.tsx"]);
    assert.equal(options.input, raw); return result;
  });
  assert.deepEqual(reply({ status: 0, stdout: JSON.stringify(accepted), stderr: "" }), accepted);
  assert.equal(reply({ status: 2, stdout: "", stderr: "syntax refused" }).status, "native_rejected");
  for (const result of [{ status: 2, stdout: "{}", stderr: "syntax refused" }, { status: 2, stdout: "", stderr: "" },
    { status: 1, stdout: "", stderr: "crash" }, { status: null, signal: "SIGKILL", stdout: "", stderr: "" },
    { status: 0, stdout: "{}", stderr: "unexpected" }, { status: 0, stdout: "invalid json", stderr: "" },
    { error: new Error("spawn failed") }]) assert.throws(() => reply(result));
});
