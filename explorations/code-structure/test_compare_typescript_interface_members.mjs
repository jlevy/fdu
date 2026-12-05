import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import test from "node:test";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import { compareInterfaceMemberSources, projectNativeInterfaceMembers, projectOxcInterfaceMembers, projectTypeScriptInterfaceMembers } from "./compare_typescript_interface_members.mjs";

const ts = loadTypeScript(process.env.TYPESCRIPT_DIR);
const oxc = await loadOxc(process.env.OXC_DIR);
const nativeProbe = process.env.JAVASCRIPT_PROBE;
const nativeSyntaxProbe = process.env.JAVASCRIPT_SYNTAX_PROBE ?? nativeProbe;
if (process.env.FDU_REQUIRE_NATIVE_INTERFACE_MEMBERS === "1") assert.ok(nativeProbe, "Native interface-member controls require JAVASCRIPT_PROBE");
const projectors = [projectTypeScriptInterfaceMembers.bind(null, ts), projectOxcInterfaceMembers.bind(null, oxc)];
if (nativeProbe) projectors.push(projectNativeInterfaceMembers.bind(null, nativeProbe));

function checkNativeSyntax(filename, source, status, firstMessage) {
  if (!nativeSyntaxProbe) return;
  const result = spawnSync(nativeSyntaxProbe, ["--entities", "--stdin", filename], {
    input: source, encoding: "utf8", timeout: 30_000,
  });
  assert.ifError(result.error);
  assert.equal(result.status, status === "accepted" ? 0 : 2, `${filename}: ${source}\n${result.stderr}`);
  if (status === "native_rejected") {
    assert.equal(result.stdout, "", "Native syntax refusal emitted partial facts");
    assert.ok(result.stderr.trim(), "Native syntax refusal has no diagnostic");
    if (firstMessage) assert.equal(/message: "([^"]+)"/u.exec(result.stderr)?.[1], `${firstMessage}.`);
  } else assert.equal(result.stderr, "");
}

function check(source, filename = "member.tsx") {
  const raw = Buffer.from(source);
  const reference = projectTypeScriptInterfaceMembers(ts, filename, raw);
  const candidate = projectOxcInterfaceMembers(oxc, filename, raw);
  assert.equal(reference.status, "accepted", JSON.stringify(reference));
  assert.deepEqual(candidate, reference, source);
  if (nativeProbe) assert.deepEqual(projectNativeInterfaceMembers(nativeProbe, filename, raw), reference, source);
  checkNativeSyntax(filename, source, "accepted");
  return reference.interfaceMembers;
}

test("an authored property keeps its complete range, owner, key and type", () => {
  const raw = Buffer.from("interface I { readonly x?: T; }");
  const expected = { status: "accepted", diagnostics: [], interfaceMembers: [{
    kind: "property", owner: 10, index: 0, span: [14, 29],
    key: { kind: "identifier", span: [23, 24], raw: "x" },
    optional: true, readonly: true, typeSpan: [27, 28],
  }] };
  for (const project of projectors) {
    assert.deepEqual(project("member.ts", raw), expected);
  }
});

test("all five member kinds preserve authored UTF-8 envelopes, keys and return types", () => {
  const source = "\uFEFF// 🦀\r\nexport interface \\u0049<T> {\r\n" +
    " /** doc */ readonly \\u0070?: (T),\r\n" +
    ' "quoted\\u006b"?<U>(x: U): T;\r\n' +
    " 0x10: string\r\n" +
    " [ /* lead */ (Symbol.iterator) /* tail */ ](): Iterator<T>;\r\n" +
    " <U>(x: U): T;\r\n new <U>(x: U): I<T>;\r\n readonly [key: string]: T;\r\n" +
    " constructor(): I<T>;\r\n new?: T;\r\n missingType?;\r\n}\r\n";
  const raw = Buffer.from(source);
  const expected = [
    ["property", "readonly \\u0070?: (T),", "identifier", "\\u0070", "(T)", true, true],
    ["method", '"quoted\\u006b"?<U>(x: U): T;', "string", '"quoted\\u006b"', "T", true, false],
    ["property", "0x10: string", "number", "0x10", "string", false, false],
    ["method", "[ /* lead */ (Symbol.iterator) /* tail */ ](): Iterator<T>;", "computed", "(Symbol.iterator)", "Iterator<T>", false, false],
    ["call", "<U>(x: U): T;", null, null, "T", false, false],
    ["construct", "new <U>(x: U): I<T>;", null, null, "I<T>", false, false],
    ["index", "readonly [key: string]: T;", null, null, "T", false, true],
    ["method", "constructor(): I<T>;", "identifier", "constructor", "I<T>", false, false],
    ["property", "new?: T;", "identifier", "new", "T", true, false],
    ["property", "missingType?;", "identifier", "missingType", null, true, false],
  ];
  const rows = check(source);
  assert.equal(rows.length, expected.length);
  let end = 0;
  for (const [index, [kind, text, keyKind, keyText, typeText, optional, readonly]] of expected.entries()) {
    const start = raw.indexOf(text, end);
    assert.ok(start >= end, text);
    end = start + Buffer.byteLength(text);
    const keyStart = keyText ? raw.indexOf(keyText, start) : null;
    const typeStart = typeText ? start + Buffer.byteLength(text.slice(0, text.lastIndexOf(typeText))) : null;
    assert.deepEqual(rows[index], {
      kind, owner: raw.indexOf("\\u0049"), index, span: [start, end],
      key: keyText ? { kind: keyKind, span: [keyStart, keyStart + Buffer.byteLength(keyText)], raw: keyText } : null,
      optional, readonly, typeSpan: typeText ? [typeStart, typeStart + Buffer.byteLength(typeText)] : null,
    });
  }
});

test("overloads, merging and nested interface owners stay distinct; type literals do not leak", () => {
  const source = "interface I { f(x: 1): T; f(x: 2): U; p: { nested: T; new(): U }; }\n" +
    "interface I { p: string } namespace N { export interface I { local(): void; } }\n" +
    "function outer() { interface Local { q: number } }\n" +
    "type Unprojected = { extra: T }; class C { extra: T; }";
  for (const extension of ["ts", "tsx", "mts", "cts"]) {
    const rows = check(source, `member.${extension}`);
    assert.deepEqual(rows.map(({ key }) => key.raw), ["f", "f", "p", "p", "local", "q"]);
    assert.deepEqual(rows.map(({ index }) => index), [0, 1, 2, 0, 0, 0]);
    assert.equal(new Set(rows.map(({ owner }) => owner)).size, 4);
  }
  assert.equal(check("interface I { f(x: 1): T; f(x: 2): U; } interface I { p: string }", "owners.d.ts").length, 3);
  assert.deepEqual(check("interface Empty {} type T = { x: number }; class C { x: number }"), []);
  assert.equal(check("interface I { [(() => { interface Inner { x: T } return key; })()]: T }").length, 2);
});

test("written unresolved types and parser-admitted signatures do not invoke semantic checking", () => {
  const rows = check("interface I { method(a: Missing = 1): Unknown; method(a?: T, b?: U): V; [symbol]: Unknown; }" +
    "interface I { method(): Different; }");
  assert.equal(rows.length, 4);
});

test("malformed surrounding declarations refuse the complete interface projection", () => {
  for (const declaration of [
    "const value;", "const first = value, second;", "var;", "declare const;",
    "const\nexport\nenum E { A }", "let { value };", "using resource;",
    "async function f() { await using resource; }",
    "function nested() { const value; }", "for (const value; ; ) {}",
    "for (let [value]; ; ) {}", "namespace Local { const value; }",
    "for (const; ; ) {}", "for (var; ; ) {}",
    "for (using value; ; ) {}", "for (using first = resource, second; ; ) {}",
    "async function f() { for (await using value; ; ) {} }", "for (using value in source) {}",
  ]) {
    const raw = Buffer.from(`interface I { good: T }
${declaration}`);
    for (const project of projectors) {
      const result = project("variables.ts", raw);
      assert.equal(result.status, "native_rejected", `${declaration}: ${JSON.stringify(result)}`);
      assert.deepEqual(result.interfaceMembers, []);
    }
  }
});

test("ambient declarations and for-in/of bindings keep their interface facts", () => {
  const declaration = "interface I { good: Unknown }";
  const invalidAmbientUsing = Buffer.from(`for (using resource; ; ) {} ${declaration}`);
  for (const project of projectors) {
    assert.equal(project("resource.d.ts", invalidAmbientUsing).status, "native_rejected");
  }
  for (const suffix of ["ts", "tsx", "mts", "cts"]) {
    assert.equal(check(`for (let; ; ) {} ${declaration}`, `variables.${suffix}`).length, 1);
    assert.equal(check(`for (let in source) {} ${declaration}`, `variables.${suffix}`).length, 1);
    assert.equal(check(`for (using value of source) {} ${declaration}`, `variables.${suffix}`).length, 1);
  }
  assert.equal(check(`const value: Missing; ${declaration}`, "variables.d.ts").length, 1);
  assert.equal(check(`export declare const value: Missing; declare namespace Scope {
    const nested: Missing; ${declaration}
  }`, "variables.ts").length, 1);
  assert.equal(check(`const [normal] = missing; let uninitialized: Missing;
    for (const key in missing) {} for (const [value] of missing) {}
    for (const initial = missing; ; ) {} ${declaration}
  `, "variables.ts").length, 1);
});

test("resource declarations refuse the whole file in explicit and inherited ambient scopes", () => {
  const declaration = "interface I { good: Unknown }";
  for (const [filename, source] of [
    ["ambient.ts", "declare using resource = missing;"],
    ["ambient.mts", "export declare await using resource = missing;"],
    ["ambient.tsx", "declare namespace Outer.Inner { using resource = missing; }"],
    ["ambient.cts", 'declare module "external" { using resource = missing; }'],
    ["ambient.ts", "export {}; declare global { using resource = missing; }"],
    ["ambient.ts", "declare namespace N { for (using value of missing) {} }"],
    ["ambient.ts", "declare const wrapper = () => { using resource = missing; };"],
    ["theme.d.css.ts", "using resource = missing;"],
    ...["ts", "mts", "cts"].flatMap((suffix) => [
      [`ambient.d.${suffix}`, "using resource = missing;"],
      [`ambient.d.${suffix}`, "async function f() { await using resource = missing; }"],
    ]),
  ]) {
    for (const project of projectors) {
      const result = project(filename, Buffer.from(`${declaration} ${source}`));
      assert.equal(result.status, "native_rejected", `${filename}: ${source}`);
      assert.deepEqual(result.interfaceMembers, []);
    }
  }
  for (const filename of ["ordinary.ts", "ordinary.d.tsx", "theme.d.css.mts", "nested/.d.ts", "path.d.css/ordinary.ts"]) {
    assert.equal(check(`using resource = missing; for (using value of missing) {} ${declaration}`, filename).length, 1);
  }
  assert.equal(check(`declare namespace N { const using: Missing; } using resource = missing; ${declaration}`, "ordinary.ts").length, 1);
});

test("decorators precede a declaration's own ambient context", () => {
  const member = "interface I { good: Unknown }";
  const decorator = "@decorate(() => { using resource = missing; })";
  assert.equal(check(`${member} ${decorator} declare class C {}`).length, 1);
  assert.equal(check(`${member} class C { ${decorator} declare p: T; }`).length, 1);
  assert.equal(check(`${member} @decorate(async () => { await using value = missing; }) declare class C {}`).length, 1);
  for (const project of projectors) {
    const nested = Buffer.from(`${member} declare namespace N { ${decorator} class C {} }`);
    assert.equal(project("ambient.ts", nested).status, "native_rejected");
  }
});

test("decorated declare classes follow the native export and enclosing scopes", () => {
  const member = "interface I { good: Unknown }";
  const body = "class C extends (() => { using resource = missing; return Base; })() {}";
  for (const declaration of [
    `@dec declare ${body}`, `@dec declare abstract ${body}`, `export @dec declare ${body}`,
    `namespace N { @dec declare ${body} }`,
  ]) {
    assert.equal(check(`${member} ${declaration}`, "ordinary.ts").length, 1);
  }
  for (const [filename, declaration] of [
    ["ordinary.ts", `declare ${body}`], ["ordinary.ts", `@dec export declare ${body}`],
    ["ordinary.ts", `declare namespace N { @dec class C extends (() => { using x = y; return Base; })() {} }`],
    ["ambient.d.ts", `@dec declare ${body}`],
  ]) {
    for (const project of projectors) {
      const result = project(filename, Buffer.from(`${member} ${declaration}`));
      assert.equal(result.status, "native_rejected", declaration);
      assert.deepEqual(result.interfaceMembers, []);
    }
  }
});

test("native class modifier order and decorator statement boundaries refuse every row", () => {
  const member = "interface I { good: Unknown }";
  for (const declaration of [
    "abstract declare class C {}", "@dec abstract declare class C {}",
    "abstract declare class {}", "@dec abstract /* order */ declare class {}",
    "export @dec abstract /* order */ declare class C {}",
    "export default @dec declare class C {}", "export default @dec declare abstract class C {}",
    "declare @dec class C {}", "declare /* same line */ @dec class C {}",
    "namespace N { declare @dec class C {} }", "function f() { declare @dec class C {} }",
  ]) {
    const source = `${member} ${declaration}`;
    for (const project of projectors) {
      const result = project("ordinary.ts", Buffer.from(source));
      assert.equal(result.status, "native_rejected", declaration);
      assert.deepEqual(result.interfaceMembers, []);
    }
    checkNativeSyntax("ordinary.ts", source, "native_rejected");
  }
  for (const declaration of [
    "declare abstract class C {}", "@dec declare abstract class C {}",
    "declare abstract class {}", "@dec declare /* class name is optional */ abstract class {}",
    "declare abstract class<T> {}", "declare abstract class extends Base {}",
    'declare abstract class implements Base<"abstract declare"> {}',
    'export declare abstract class implements Base<{ label: "abstract declare" }> {}',
    "@dec('abstract declare') declare /* abstract declare */ abstract class C {}",
    "export @dec declare abstract class C {}", "export default @dec abstract class C {}",
    "@dec export default abstract class C {}", "declare; @dec class C {}",
    "declare\n@dec class C {}", "declare /*\n*/ @dec class C {}",
    "declare\u2028@dec class C {}", "declare\u2029@dec class C {}",
  ]) {
    const source = `${member} ${declaration}`;
    assert.equal(check(source, "ordinary.ts").length, 1);
    checkNativeSyntax("ordinary.ts", source, "accepted");
  }
});

function checkAdmissionRefusal(source, filename, firstMessage) {
  const raw = Buffer.from(source);
  for (const [index, project] of projectors.entries()) {
    const result = project(filename, raw);
    assert.equal(result.status, "native_rejected", `${filename}: ${source}`);
    assert.deepEqual(result.interfaceMembers, []);
    assert.ok(result.diagnostics.length);
    if (firstMessage && index < 2) assert.equal(result.diagnostics[0].message, firstMessage);
  }
  checkNativeSyntax(filename, source, "native_rejected", firstMessage);
}

test("declare before export in one parsed statement refuses without mistaking an ASI boundary", () => {
  const member = "interface Prior { good: Unknown }";
  const declarations = [
    "declare export class C {}",
    "declare /* export */ export const value: T;",
    "declare export function f(): void;",
    "declare export interface I {}",
    "declare export type Alias = T;",
    "declare export enum E { A }",
    "declare export namespace N {}",
    'declare export module "external" {}',
    "declare export {};",
    "declare export = value;",
    "declare export as namespace N;",
  ];
  const ordinary = ["ordinary.ts", "ordinary.tsx", "ordinary.mts", "ordinary.cts", ".d.ts"];
  const ambient = ["ambient.d.ts", "ambient.d.mts", "ambient.d.cts", "theme.d.css.ts"];
  for (const filename of [...ordinary, ...ambient]) {
    for (const declaration of declarations) checkAdmissionRefusal(`${member}\n${declaration}`, filename);
    assert.equal(check(`${member}\nexport /* declare export */ declare class C {}`, filename).length, 1);
  }
  for (const separator of [";", "\n", "\u2028", "\u2029", " /*\r\n*/ "]) {
    const source = `${member}\ndeclare${separator}export class C {}`;
    for (const filename of ordinary) assert.equal(check(source, filename).length, 1);
    for (const filename of ambient) checkAdmissionRefusal(source, filename);
  }
});

test("ambient prologues and direct statement lists follow native scope boundaries", () => {
  const member = "interface Prior { good: Unknown }";
  const statements = ["call();", "0;", ";", "{}", "if (value) {}", '("text");', '"text" + value;', '"late";'];
  for (const statement of statements) {
    for (const filename of ["ambient.d.ts", "ambient.d.mts", "ambient.d.cts", "theme.d.css.ts"]) {
      checkAdmissionRefusal(`${member}\n${statement}`, filename);
    }
    for (const prefix of ["declare namespace N", "declare namespace N.Inner", "declare module N",
      'declare module "external" { namespace Inner']) {
      const closing = prefix.includes("{") ? "} }" : "}";
      checkAdmissionRefusal(`${prefix} { ${member}\n${statement} ${closing}`, "ordinary.ts");
    }
    for (const source of [`${member} namespace Normal { ${statement} }`,
      `${member} declare module "external" { ${statement} }`,
      `${member} export {}; declare global { ${statement} }`]) {
      assert.equal(check(source, "ordinary.ts").length, 1);
    }
  }
  const prologue = '"one"; ""; "two"\n';
  assert.equal(check(`${prologue}${member}`, "ambient.d.ts").length, 1);
  assert.equal(check(`declare namespace N.Inner { ${prologue}${member} }`, "ordinary.ts").length, 1);
  assert.equal(check(`declare namespace N { export const value: T; ${member} }`, "ordinary.ts").length, 1);
});

test("internal namespaces refuse external module statements but preserve local exports", () => {
  const member = "interface Prior { good: Unknown }";
  const statements = [
    "export default value;",
    "export default class C {}",
    "export default function f() {}",
    "export = value;",
    'export {value} from "external";',
    'export * from "external";',
    "export as namespace Exported;",
    'import {value} from "external";',
    'import type {Value} from "external";',
    'import value = require("external");',
    'export import value = require("external");',
  ];
  const shells = [
    (statement) => `namespace Local { ${statement} }`,
    (statement) => `declare namespace Local.Inner { ${statement} }`,
    (statement) => `declare module Named { ${statement} }`,
    (statement) => `declare module "outer" { namespace Inner { ${statement} } }`,
  ];
  for (const filename of ["ordinary.ts", "ordinary.tsx", "ordinary.cts", "ambient.d.mts", ".d.ts"]) {
    for (const statement of statements) {
      for (const wrap of shells) checkAdmissionRefusal(`${member}
${wrap(statement)}`, filename);
    }
  }
  for (const statement of ["export {value};", "import value = Outer.value;",
    "export import value = Outer.value;", "export const value = 1;"]) {
    assert.equal(check(`${member} namespace Local { ${statement} }`, "ordinary.ts").length, 1);
  }
  for (const statement of ["export = value;", "export as namespace Exported;",
    'export {value} from "external";', 'import value = require("external");']) {
    for (const source of [`${member}
${statement}`,
      `${member} declare module "quoted" { ${statement} }`,
      `${member} export {}; declare global { ${statement} }`]) {
      assert.equal(check(source, "ordinary.ts").length, 1);
    }
  }
});

test("const admission uses the native ambient filename and explicit declarations", () => {
  const member = "interface Prior { good: Unknown }";
  const consts = ["const value: Unknown;", "namespace Local { const value: Unknown; }"];
  for (const declaration of consts) {
    for (const filename of ["ordinary.ts", ".d.ts", ".d.mts", ".d.cts"]) {
      checkAdmissionRefusal(`${member} ${declaration}`, filename);
    }
    for (const filename of ["ambient.d.ts", "ambient.d.mts", "ambient.d.cts", "theme.d.css.ts"]) {
      assert.equal(check(`${member} ${declaration}`, filename).length, 1);
    }
  }
  for (const declaration of [
    "declare const value: Unknown;",
    "declare namespace Local { const value: Unknown; }",
    "const value = 1;",
    "for (const value in values) {}",
    "for (const [value] of values) {}",
  ]) assert.equal(check(`${member} ${declaration}`, ".d.ts").length, 1);
});

test("ambient variable initializers require an unannotated const binding", () => {
  const member = "interface Prior { good: Unknown }";
  for (const [filename, declaration] of [
    ["ordinary.ts", "declare namespace Outer.Inner { var [value] = source; }"],
    ["ordinary.ts", 'declare module "quoted" { let {value} = source; }'],
    ["ordinary.ts", 'declare module "quoted" { for (var value = source;;) {} }'],
    ["ordinary.ts", "export {}; declare global { const [value]: T = source; }"],
    ["ordinary.ts", "export declare const first = 1, second: T = source;"],
    ["named.d.ts", "var value = 1;"],
    ["named.d.mts", "export let value = 1;"],
    ["named.d.cts", "const {value}: T = source;"],
    ["theme.d.css.ts", "const value: T = source;"],
  ]) checkAdmissionRefusal(`${member} ${declaration}`, filename);

  for (const [filename, declaration] of [
    ["ordinary.ts", "declare namespace Outer.Inner { const [value] = source; }"],
    ["ordinary.ts", 'declare module "quoted" { const {value} = makeValue(); }'],
    ["ordinary.ts", 'declare module "quoted" { for (const [value] of source) {} }'],
    ["ordinary.ts", "export {}; declare global { const value: T; var [binding]: T; }"],
    ["named.d.ts", "const first = 1, second = makeValue(); let {value}: T;"],
    ["named.d.mts", "const {value}: T; var other: T;"],
    [".d.ts", "var [value]: T = source;"],
    [".d.mts", "let {value}: T = source;"],
    [".d.cts", "const value: T = source;"],
  ]) assert.equal(check(`${member} ${declaration}`, filename).length, 1);
});

test("ambient declarations refuse implementations but admit overload signatures", () => {
  const member = "interface Prior { good: Unknown }";
  for (const [filename, declaration] of [
    ["ordinary.ts", "declare function f() {}"],
    ["ordinary.ts", "declare namespace Outer.Inner { export function f() {} }"],
    ["ordinary.ts", 'declare module "quoted" { export default function f() {} }'],
    ["ordinary.ts", 'declare module "quoted" { export default async function() {} }'],
    ["ordinary.ts", 'declare module "quoted" { export default function* f() {} }'],
    ["ordinary.ts", "export {}; declare global { function f() {} }"],
    ["named.d.mts", "export default function() {}"],
    ["ordinary.ts", 'declare module "quoted" { export default class C { method() {} } }'],
    ["named.d.ts", "class C { constructor() {} }"],
    ["named.d.cts", "class C { get value() { return 1; } }"],
    ["theme.d.css.ts", "class C { set value(x: T) {} }"],
    ["ordinary.ts", "declare const C = class { method() {} };"],
    ["ordinary.ts", "@dec export declare class C { method() {} }"],
  ]) checkAdmissionRefusal(`${member} ${declaration}`, filename);

  for (const [filename, declaration] of [
    ["ordinary.ts", "declare function f(): T;"],
    ["ordinary.ts", 'declare module "quoted" { export default function f(): T; }'],
    ["ordinary.ts", 'declare module "quoted" { export default function(): T; }'],
    ["named.d.ts", "function f(x: A): B; function f(x: B): A;"],
    ["named.d.cts", "class C { constructor(); method(): T; get x(): T; set x(v: T); static {} }"],
    ["named.d.ts", "const f = function() {}; const o = { method() {}, get x() { return 1; }, set x(v: T) {} };"],
    [".d.ts", "export default function() {}"],
    ["ordinary.ts", "@dec declare class C { method() {} }"],
    ["ordinary.ts", "export @dec declare class C { method() {} }"],
  ]) assert.equal(check(`${member} ${declaration}`, filename).length, 1);
});

test("ambient field initializers require an unannotated readonly field; auto-accessors admit initializers", () => {
  const member = "interface Prior { good: Unknown }";
  for (const [filename, declaration] of [
    ["named.d.ts", "class C { x = 1; }"],
    ["named.d.mts", "class C { readonly x: T = 1; }"],
    ["theme.d.css.ts", 'class C { static readonly [key]: T = q; }'],
    ["ordinary.ts", "class C { declare x = q; }"],
    ["ordinary.ts", "class C { declare readonly #x: T = q; }"],
    ["ordinary.ts", 'declare class C { "x" = q; }'],
    ["ordinary.ts", 'declare module "quoted" { export class C { [key] = q; } }'],
    ["ordinary.ts", "@dec export declare class C { x = q; }"],
  ]) checkAdmissionRefusal(`${member} ${declaration}`, filename, "Initializers are not allowed in ambient contexts");

  for (const [filename, declaration] of [
    ["named.d.ts", "class C { readonly x = compute(); y: T; }"],
    ["named.d.ts", "class C { accessor x: T = q; static accessor y: T = q; }"],
    ["named.d.cts", "abstract class C { abstract accessor x: T = q; }"],
    ["ordinary.ts", "class C { declare readonly x = q; declare y: T; }"],
    ["ordinary.ts", "@dec declare class C { x = q; } export @dec declare class D { x = q; }"],
    [".d.ts", "class C { x: T = q; }"],
  ]) assert.equal(check(`${member} ${declaration}`, filename).length, 1);
});

test("generators require a body and ordinary context", () => {
  const member = "interface Prior { good: Unknown }";
  for (const [filename, declaration] of [
    ["named.d.ts", "function* f(): T;"],
    ["named.d.mts", "const f = async function* () {};"],
    ["named.d.cts", "class C { *f() {} }"],
    ["theme.d.css.ts", "class C { *f(): T; }"],
    ["ordinary.ts", "declare namespace N { const o = { async *f() {} }; }"],
    ["ordinary.ts", 'declare module "quoted" { export default function* (): T; }'],
    ["ordinary.ts", "class C { declare readonly [function*() {}] = 1; }"],
    ["named.d.ts", "class C { accessor x = function* () {}; }"],
  ]) checkAdmissionRefusal(`${member} ${declaration}`, filename, "Generators are not allowed in an ambient context");

  checkAdmissionRefusal(`${member} export default function* f() {}`, "named.d.ts",
    "An implementation cannot be declared in ambient contexts");
  for (const declaration of ["function* f(): T;", "class C { *f(): T; }", "export default function* (): T;"]) {
    checkAdmissionRefusal(`${member} ${declaration}`, "ordinary.ts", "An overload signature cannot be declared as a generator");
  }
  for (const [filename, declaration] of [
    ["ordinary.ts", "function* f() { yield* items; } class C { *f() { yield 1; } }"],
    ["ordinary.ts", "const f = async function* () {}; const o = { *f() {} };"],
    ["ordinary.ts", "function f(): T; function* f() { yield 1; }"],
    ["ordinary.ts", "class C { @dec(function*() {}) declare readonly x = 1; }"],
    ["ordinary.ts", "@dec declare class C { *f() {} }"],
    [".d.ts", "export default function* f() {}"],
  ]) assert.equal(check(`${member} ${declaration}`, filename).length, 1);
});

test("abstract class members refuse written implementations and ordinary field initializers", () => {
  const member = "interface Prior { good: Unknown }";
  for (const [filename, declaration] of [
    ["ordinary.ts", "abstract class C { abstract readonly x = q; }"],
    ["named.d.ts", "abstract class C { abstract readonly x = q; }"],
    ["ordinary.ts", "abstract class C { abstract *f() {} }"],
    ["ordinary.ts", "abstract class C { abstract f() {} }"],
    ["ordinary.ts", "abstract class C { abstract get x() { return 1; } }"],
    ["ordinary.ts", "abstract class C { abstract set x(v: T) {} }"],
  ]) checkAdmissionRefusal(`${member} ${declaration}`, filename);
  for (const filename of ["ordinary.ts", "named.d.ts"]) {
    const declaration = "abstract class C { abstract readonly x: T; abstract f(): T; " +
      "abstract get y(): T; abstract set y(v: T); abstract accessor z: T = q; }";
    assert.equal(check(`${member} ${declaration}`, filename).length, 1);
  }
});

test("abstract class members refuse incompatible modifiers and private identifiers", () => {
  const member = "interface Prior { good: Unknown }";
  for (const filename of ["ordinary.ts", "named.d.ts", ".d.ts"]) {
    for (const modifiers of ["static abstract", "abstract static", "private abstract", "abstract private"]) {
      for (const declaration of ["x: T;", "f(): T;", "get value(): T;", "accessor x: T;"]) {
        checkAdmissionRefusal(`${member} abstract class C { ${modifiers} ${declaration} }`, filename);
      }
    }
    for (const declaration of ["abstract async f(): T;", "async abstract f(): T;",
      "abstract #x: T;", "abstract #f(): T;", "abstract get #value(): T;"]) {
      checkAdmissionRefusal(`${member} abstract class C { ${declaration} }`, filename);
    }
    assert.equal(check(`${member} abstract class C { public abstract x: T; protected abstract f(): T; ` +
      `abstract accessor #value: T; abstract accessor x2 = async function() {}; }`, filename).length, 1);
  }
});

test("class field prefixes distinguish async modifiers and accessibility on private names", () => {
  const member = "interface Prior { good: Unknown }";
  checkAdmissionRefusal(`${member} abstract class C { abstract /* async */ async x: T; }`, "ordinary.ts",
    "'async' modifier cannot be used with 'abstract' modifier");
  checkAdmissionRefusal(`${member} abstract class C { async abstract x: T; }`, "ordinary.ts");
  for (const declaration of ["abstract class C { public abstract accessor #x: T; }",
    "abstract class C { protected abstract accessor #x: T; }", "class C { private accessor #x: T; }",
    "class C { public #x: T; }", "class C { protected get #x(): T; }"]) {
    checkAdmissionRefusal(`${member} ${declaration}`, "ordinary.ts");
  }
  assert.equal(check(`${member} abstract class C { abstract async: T; abstract accessor #x: T; ` +
    "public accessor ordinary: T; protected accessor [name]: T; }").length, 1);
  assert.equal(check(`${member} abstract class C { abstract async\nx: T; }`).length, 1);
});

test("class modifier order follows the native member dispatch", () => {
  const member = "interface Prior { good: Unknown }";
  for (const [declaration, message] of [
    ["override abstract f(): T;", "'abstract' modifier must precede 'override' modifier"],
    ["override /* comment */ abstract[foo](): T;", "'abstract' modifier must precede 'override' modifier"],
    ["abstract declare x: T;", "'declare' modifier must precede 'abstract' modifier"],
    ["accessor abstract x: T;", "'abstract' modifier must precede 'accessor' modifier"],
  ]) checkAdmissionRefusal(`${member} abstract class C { ${declaration} }`, "ordinary.ts", message);
  for (const declaration of ["abstract override f(): T;", "abstract /* override */ override[foo](): T;",
    "declare abstract x: T;", "abstract accessor x: T;", "readonly abstract x: T;"]) {
    assert.equal(check(`${member} abstract class C { ${declaration} }`, "ordinary.ts").length, 1);
  }
});

test("readonly uses separate ordinary method, constructor, and accessor rules", () => {
  const member = "interface Prior { good: Unknown }";
  checkAdmissionRefusal(`${member} class C { readonly f(): T; }`, "ordinary.ts");
  checkAdmissionRefusal(`${member} class C { readonly /* constructor */ constructor(); }`, "ordinary.ts",
    "'readonly' modifier can only appear on a property declaration or index signature");
  assert.equal(check(`${member} class C { readonly field: T; readonly get x(): T; readonly set x(v: T); }`,
    "ordinary.ts").length, 1);
});

test("class declare belongs on ordinary fields and can be inherited by methods and accessors", () => {
  const member = "interface Prior { good: Unknown }";
  for (const filename of ["ordinary.ts", "named.d.ts"]) {
    for (const declaration of ["declare f(): T;", "declare static prototype(): T;", "declare get value(): T;",
      "declare set value(x: T);", "declare accessor x: T;", "static declare accessor x!: T;"]) {
      checkAdmissionRefusal(`${member} class C { ${declaration} }`, filename);
    }
  }
  assert.equal(check(`${member} class C { declare x: T; static declare prototype: T; declare(): T; }`).length, 1);
  assert.equal(check(`${member} declare class C { f(): T; get x(): T; set x(v: T); accessor y: T; }`).length, 1);
});

test("class definite assignments require a typed ordinary instance field without an initializer", () => {
  const member = "interface Prior { good: Unknown }";
  for (const [filename, declaration] of [
    ["named.d.ts", "class C { field!: T; }"],
    ["named.d.mts", "class C { accessor field!: T; }"],
    ["ordinary.ts", "class C { static field!: T; }"],
    ["ordinary.ts", "class C { static accessor field!: T; }"],
    ["ordinary.ts", "class C { declare field!: T; }"],
    ["ordinary.ts", "abstract class C { abstract field!: T; }"],
    ["ordinary.ts", "abstract class C { abstract accessor field!: T; }"],
  ]) checkAdmissionRefusal(`${member} ${declaration}`, filename,
    "A definite assignment assertion '!' is not permitted in this context");
  for (const declaration of ["class C { field! = 1; }", "class C { accessor field! = 1; }"]) {
    checkAdmissionRefusal(`${member} ${declaration}`, "ordinary.ts",
      "Declarations with initializers cannot also have definite assignment assertions");
  }
  checkAdmissionRefusal(`${member} class C { field!; }`, "ordinary.ts",
    "Declarations with definite assignment assertions must also have type annotations");
  for (const filename of ["ordinary.ts", ".d.ts"]) {
    assert.equal(check(`${member} class C { field!: T; accessor x!: T; }`, filename).length, 1);
  }
});

test("variable definite assignments require a typed ordinary binding without an initializer", () => {
  const member = "interface Prior { good: Unknown }";
  for (const [filename, declaration] of [["ordinary.ts", "declare let value!: T;"],
    ["named.d.ts", "const value!: T;"], ["named.d.cts", "var value!: T;"],
    ["ordinary.ts", "declare namespace N { let value!: T; }"],
    ["ordinary.ts", 'declare module "q" { let value!: T; }']]) {
    checkAdmissionRefusal(`${member} ${declaration}`, filename,
      "A definite assignment assertion '!' is not permitted in this context");
  }
  for (const declaration of ["let value! = q;", "let value!: T = q;", "let value!;"]) {
    checkAdmissionRefusal(`${member} ${declaration}`, "ordinary.ts");
  }
  for (const filename of ["ordinary.ts", ".d.ts"]) {
    assert.equal(check(`${member} let value!: T; var other!: T;`, filename).length, 1);
  }
});

test("direct static prototype names refuse ordinary fields and methods", () => {
  const member = "interface Prior { good: Unknown }";
  for (const declaration of ["class C { static prototype: T; }", 'class C { static "prototype"() {} }',
    "class C { static get prototype() { return 1; } }", "class C { static pr\\u006ftotype: T; }"]) {
    for (const filename of ["ordinary.ts", ".d.ts"]) checkAdmissionRefusal(`${member} ${declaration}`, filename);
  }
  for (const [filename, declaration] of [
    ["named.d.ts", "class C { static prototype: T; }"],
    ["ordinary.ts", "declare class C { static prototype(): T; }"],
    ["ordinary.ts", 'class C { static ["prototype"]: T; static accessor prototype: T; }'],
    ["ordinary.ts", "class C { prototype: T; static #prototype: T; }"],
  ]) assert.equal(check(`${member} ${declaration}`, filename).length, 1);
});

test("formal rest trailing commas follow the native ambient context", () => {
  const member = "interface Prior { good: Unknown }";
  const declarations = ["function f(...x: T[],): T;", "type F = (...x: T[],) => T;",
    "class C { m(...x: T[],): T; }", "interface I { m(...x: T[],): T; }",
    "const f = (...x: T[],) => 1;", "const f = function(...x: T[],) {};",
    "const o = { m(...x: T[],) {} };", "function f(...x: T[] /* ) */ // trivia\n ,): T;"];
  for (const declaration of declarations) {
    checkAdmissionRefusal(`${member} ${declaration}`, "ordinary.ts");
    checkAdmissionRefusal(`${member} ${declaration}`, ".d.ts",
      "A rest parameter or binding pattern may not have a trailing comma");
    for (const filename of ["named.d.ts", "named.d.cts", "theme.d.css.ts"]) check(`${member} ${declaration}`, filename);
  }
  for (const declaration of ["declare function f(...x: T[],): T;", "declare class C { m(...x: T[],): T; }",
    "declare namespace N { interface I { m(...x: T[],): T } }",
    "function f(...x: T[] /* , ) */): T;", "function f(...x: T[] // , )\n): T;",
    'function f(...x: [T, ",",]): T;', "function f(x: T,): T;"]) {
    check(`${member} ${declaration}`, ".d.ts");
  }
});

test("constructor declarations apply their own modifier and signature grammar", () => {
  const member = "interface Prior { good: Unknown }";
  for (const declaration of ["class C { declare constructor(); }",
    'class C { public /* modifier */ declare/**/"constructor"(); }',
    'class C { @dec("constructor") declare constructor() {} }',
    "abstract class C { abstract constructor(); }", "class C { constructor(): T {} }"]) {
    checkAdmissionRefusal(`${member} ${declaration}`, "ordinary.ts");
    checkAdmissionRefusal(`${member} ${declaration}`, "named.d.ts");
  }
  for (const declaration of ["class C { constructor(this: C) {} }", "class C { constructor<T>() {} }"]) {
    checkAdmissionRefusal(`${member} ${declaration}`, "ordinary.ts");
  }
  for (const declaration of ['class C { @dec("declare") /* declare */ constructor() {} }',
    "class C { protected declare\nconstructor() {} }", "abstract class C { protected constructor() {} }",
    'class C { static constructor(): T; ["constructor"](): T; }',
    "declare class C { constructor(); }"]) {
    assert.equal(check(`${member} ${declaration}`, "ordinary.ts").length, 1);
  }
});

test("native constructor-name restrictions cover quoted methods and preserve computed and static names", () => {
  const member = "interface Prior { good: Unknown }";
  for (const declaration of ['class C { "constructor"<T>(); }',
    String.raw`class C { "construc\u0074or"<T>(); }`,
    'abstract class C { abstract "constructor"<T>(); }',
    'class C { async constructor() {} }', 'class C { async "constructor"() {} }',
    'class C { *constructor() {} }', 'class C { *"constructor"() {} }']) {
    checkAdmissionRefusal(`${member} ${declaration}`, "ordinary.ts");
  }
  for (const declaration of ['class C { static async "constructor"<T>() {} }',
    'class C { static *constructor() {} }', 'class C { async ["constructor"]() {} }',
    'class C { *["constructor"]() {} }', 'class C { ["constructor"]<T>(): T; }',
    'class C { "constructor"(public x:T) {} }']) {
    assert.equal(check(`${member} ${declaration}`, "ordinary.ts").length, 1);
  }
});

test("auto-accessor modifiers are refused on class methods and constructors", () => {
  const member = "interface Prior { good: Unknown }";
  for (const declaration of ["accessor constructor();", 'accessor "constructor"<T>();',
    "accessor /* written */ m<T>(): T;", 'accessor ["m"]() {}',
    "accessor get x(): T;", "accessor set x(v: T);"]) {
    checkAdmissionRefusal(`${member} class C { ${declaration} }`, "ordinary.ts",
      "'accessor' modifier can only appear on a property declaration");
  }
  assert.equal(check(`${member} class C { accessor value:T; get accessor() { return 1; } ` +
    '@dec("accessor") [key]() {} }', "ordinary.ts").length, 1);
});

test("constructor parameter properties cannot be rest parameters", () => {
  const member = "interface Prior { good: Unknown }";
  for (const modifiers of ["public", "private", "protected", "readonly", "protected readonly", "public override"]) {
    checkAdmissionRefusal(`${member} class C { constructor(${modifiers} ...x: T[]) {} }`, "ordinary.ts");
    checkAdmissionRefusal(`${member} declare class C { constructor(${modifiers} ...x: T[],); }`, "ordinary.ts");
    checkAdmissionRefusal(`${member} class C { constructor(${modifiers} ...x: T[]); }`, "named.d.ts");
  }
  assert.equal(check(`${member} class C { constructor(public value: T, ...args: T[]) {} }`).length, 1);
  assert.equal(check(`${member} declare class C { constructor(readonly value: T, ...args: T[],); }`).length, 1);
});

test("native parameter decorators are limited to class methods and constructors", () => {
  const member = "interface Prior { good: Unknown }";
  for (const filename of ["ordinary.ts", ".d.ts", "ordinary.cts"]) {
    for (const declaration of ["function f(@dec value:T) {}", "function f(@dec ...args:T[]) {}",
      "export default function f(@dec ...args:T[]) {}", "const f = function(@dec ...args:T[]) {};",
      "const f = (@dec ...args:T[]) => 1;", "const o = { m(@dec value:T) {} };",
      "const o = { m(@dec ...args:T[]) {} };", "const o = { set x(@dec value:T) {} };",
      "class C { field = function(@dec value:T) {}; }"]) {
      checkAdmissionRefusal(`${member} ${declaration}`, filename);
    }
  }
  for (const declaration of ["class C { m(@dec value:T) {} }", "class C { constructor(@dec public value:T) {} }",
    "class C { set x(@dec value:T) {} }", "const C = class { m(@dec value:T) {} };",
    "declare class C { constructor(@dec value:T); }"]) {
    assert.equal(check(`${member} ${declaration}`, "ordinary.ts").length, 1);
  }
  // The pinned older Oxc parser refuses decorated class rest parameters before extraction.
  // Native and TypeScript still admit these inputs with their decorators intact.
  for (const declaration of ["class C { constructor(@dec ...args:T[]) {} }",
    "class C { m(@dec ...args:T[]) {} }", "declare class C { m(@dec ...args:T[],): T; }"]) {
    const source = `${member} ${declaration}`;
    const result = projectTypeScriptInterfaceMembers(ts, "ordinary.ts", Buffer.from(source));
    assert.equal(result.status, "accepted", declaration);
    assert.equal(result.interfaceMembers.length, 1);
    checkNativeSyntax("ordinary.ts", source, "accepted");
  }
});

test("index signature parameters retain the native parameter-list syntax checks", () => {
  const prior = "interface Prior { p: T }";
  for (const declaration of ["class C", "interface Shape"]) {
    checkAdmissionRefusal(`${prior} ${declaration} { [first: string, @dec second: string]: T; }`, "ordinary.ts");
  }
  for (const parameters of [
    "first?: string, second: string",
    "first: string, ...second: string,",
    "first: string, second?: string = value",
  ]) {
    checkAdmissionRefusal(`${prior} class C { [${parameters}]: T; }`, "ordinary.ts");
  }
  assert.equal(check(`${prior} class C { readonly [key: string]: T; }`, "ordinary.ts").length, 1);
});

test("a class index signature requires one unmodified typed binding", () => {
  const prior = "interface Prior { p: T }";
  const scopes = [(member) => `class C { ${member} }`, (member) => `const C = class { ${member} };`,
    (member) => `declare class C { ${member} }`];
  for (const filename of ["ordinary.ts", "ordinary.tsx", "named.d.ts"]) for (const scope of scopes) {
    for (const member of ["[first: string, second: string]: T;", "[public key: string]: T;",
      "[first: string, public second: string]: T;", "[key?: string]: T;", "[...key: string]: T;",
      "[key: string = value]: T;", "[key: string, /* comma */]: T;", "[key: string];", "[]: T;"]) {
      checkAdmissionRefusal(`${prior} ${scope(member)}`, filename);
    }
    const members = "readonly [key: string]: T; [readonly: string]: T; [public: string]: T; " +
      "[constructor: string]: T; [static: any]: T;";
    assert.equal(check(`${prior} ${scope(members)}`, filename).length, 1);
  }
});

test("class index modifiers allow static followed by readonly", () => {
  const prior = "interface Prior { p: T }";
  for (const modifier of ["readonly static", "readonly readonly", "public", "private", "protected",
    "declare", "abstract", "override", "accessor", "async", "@dec"]) {
    checkAdmissionRefusal(`${prior} abstract class C { ${modifier} [key: string]: T; }`, "ordinary.ts");
  }
  assert.equal(check(`${prior} class C { static [key: symbol]: T; static readonly [key: (boolean)]: T; ` +
    '[key: `tag${string}`]: T; public [computed]: T; }', "ordinary.ts").length, 1);
  const accepted = check(`${prior} interface Other { readonly [public: string]: T; } ` +
    "type Shape = { readonly [constructor: string]: T; };", "ordinary.ts");
  assert.equal(accepted.length, 2);
});

test("the explicit this parameter occupies only the leading formal position", () => {
  const member = "interface Prior { good: Unknown }";
  for (const declaration of ["function f(value: T, this: C) {}", "class C { m(this: C, this: T) {} }",
    "class C { set value(this: C, this: T) {} }", "const o = { m(value: T, this: C) {} };",
    "const f = function(value: T, this: C) {};", "const f = (this: C, value: T) => value;",
    "class C { m(@dec this: C) {} }", "function f(...this: C[]) {}"]) {
    checkAdmissionRefusal(`${member} ${declaration}`, "ordinary.ts");
  }
  for (const declaration of ["function f(this: C, value: T) {}", "function f(this) {}",
    "class C { static constructor(this: C) {} m(this: C, {this: label}: T) {} }",
    "const o = { m(this: C, value: T) {}, set value(this: C, v: T) {} };"]) {
    assert.equal(check(`${member} ${declaration}`, "ordinary.ts").length, 1);
  }
});

test("ordinary parameter properties require the native constructor dispatch", () => {
  const member = "interface Prior { good: Unknown }";
  for (const modifier of ["public", "private", "protected", "readonly", "override"]) {
    for (const source of [`class C { m(${modifier} value:T) {} }`,
      `class C { m(@dec ${modifier} value:T) {} }`, `class C { static m(@dec ${modifier} value:T) {} }`,
      `class C { set x(@dec ${modifier} value:T) {} }`, `const C = class { m(${modifier} value:T) {} };`,
      `function f(${modifier} value:T) {}`]) {
      checkAdmissionRefusal(`${member} ${source}`, "ordinary.ts");
    }
  }
  for (const declaration of ['class C { ["constructor"](public x:T) {} }',
    "class C { static constructor(@dec public x:T) {} }", "class C { constructor(public {x}:T) {} }",
    "class C { constructor(public [x]:T) {} }", "class C { constructor(public constructor:T) {} }"]) {
    checkAdmissionRefusal(`${member} ${declaration}`, "ordinary.ts");
  }
  for (const declaration of ["class C { constructor(@dec public value:T, private other:T = q) {} }",
    'class C { "constructor"(protected readonly value:T) {} }',
    "declare class C { constructor(readonly value:T); }", "class C { m(@dec value:T) {} }",
    "class C { constructor({x}:T, constructor:T) {} }"]) {
    assert.equal(check(`${member} ${declaration}`, "ordinary.ts").length, 1);
  }
});

test("native formal rest parameters refuse optionality and initializers", () => {
  const member = "interface Prior { good: Unknown }";
  for (const declaration of ["function f(...x?: T[]): T;", "function f(...x: T[] = []): T;",
    "function f(...x = []) {}", "class C { m(...x?: T[]): T; }",
    "const o = { m(...x = []) {} };", "const f = (...x?: T[]) => 1;",
    "type F = (...x?: T[]) => T;"]) {
    checkAdmissionRefusal(`${member} ${declaration}`, "ordinary.ts");
  }
  checkAdmissionRefusal(`${member} declare function f(...x?: T[]): T;`, "ordinary.ts");
  checkAdmissionRefusal(`${member} function f(...x: T[] = []): T;`, "named.d.mts");
  for (const declaration of ["function f(x?: T, ...tail: T[]): T;", "function f(x = [], ...tail: T[]): T;",
    "function f(...[first]: T[]): T;", "function f(...tail: [value?: T]): T;"]) {
    assert.equal(check(`${member} ${declaration}`, "ordinary.ts").length, 1);
  }
});

test("native class and object accessors apply their formal parameter grammar", () => {
  const member = "interface Prior { good: Unknown }";
  for (const accessor of ["get x<T>() { return 1; }", "get x(v: T) { return 1; }", "set x(this: C) {}",
    "set x(v: T, extra: T) {}", "set x(v: T): void {}", "set x(v?: T) {}", "set x(v: T = q) {}",
    "set x(...v: T[]) {}"]) {
    checkAdmissionRefusal(`${member} class C { ${accessor} }`, "ordinary.ts");
    checkAdmissionRefusal(`${member} const o = { ${accessor} };`, "ordinary.ts");
  }
  for (const declaration of ['class C { get "constructor"() { return 1; } }', "class C { accessor x?: T; }"]) {
    checkAdmissionRefusal(`${member} ${declaration}`, "ordinary.ts");
  }
  checkAdmissionRefusal(`${member} class C { set x(v: T): void; }`, "named.d.ts");
  checkAdmissionRefusal(`${member} interface I { set x(this: C, v: T); }`, "ordinary.ts");
  for (const [filename, declaration] of [
    ["ordinary.ts", "class C { get x(this: C) { return 1; } set x(this: C, v: T) {} }"],
    ["ordinary.ts", "class C { set x({v}: T) {} accessor y: T; }"],
    ["ordinary.ts", 'class C { static get constructor() { return 1; } set ["constructor"](x: T) {} }'],
    ["ordinary.ts", "const o = { get constructor() { return 1; }, get x(this: C) { return 1; }, set x(this: C, v: T) {} };"],
    ["named.d.ts", "class C { get x(this: C): T; set x(this: C, v: T); }"],
  ]) assert.equal(check(`${member} ${declaration}`, filename).length, 1);
});

test("bare declaration filenames require initialization for destructuring bindings", () => {
  const member = "interface Prior { good: Unknown }";
  for (const filename of [".d.ts", ".d.mts", ".d.cts"]) {
    for (const declaration of ["let {value}: Unknown;", "var [value]: Unknown;", "for (let {value};;) {}"]) {
      checkAdmissionRefusal(`${member} ${declaration}`, filename);
    }
    for (const declaration of ["let {value} = source;", "for (let {value} of source) {}",
      "for (var [value] in source) {}"]) {
      assert.equal(check(`${member} ${declaration}`, filename).length, 1);
    }
  }
  assert.equal(check(`${member} let {value}: Unknown; var [other]: Unknown;`, "named.d.ts").length, 1);
});

test("type-only import aliases require an external module reference", () => {
  const member = "interface Prior { good: Unknown }";
  for (const source of [`${member} import type Alias = Scope.Value;`,
    `${member} namespace Scope { import type Alias = Other.Value; }`,
    `${member} declare module "quoted" { export import type Alias = Other.Value; }`]) {
    checkAdmissionRefusal(source, "ordinary.ts");
  }
  for (const source of [`${member} import type Alias = require("external");`,
    `${member} declare module "quoted" { import type Alias = require("external"); }`,
    `${member} namespace Scope { import Alias = Other.Value; }`]) {
    assert.equal(check(source, "ordinary.ts").length, 1);
  }
});

test("redundant direct declare is refused only inside the native ambient context", () => {
  const member = "interface Prior { good: Unknown }";
  for (const declaration of ["declare const value: Unknown;", "declare function f(): void;",
    "declare class C {}", "declare enum E { A }", "declare interface I {}",
    "declare type Alias = Unknown;", 'declare module "inner" {}', "declare namespace Inner {}"]) {
    for (const source of [`${member} declare namespace Named { ${declaration} }`,
      `${member} declare module "outer" { ${declaration} }`,
      `${member} export {}; declare global { ${declaration} }`]) {
      checkAdmissionRefusal(source, "ordinary.ts");
    }
    const records = check(`${member} ${declaration}`, "ambient.d.ts");
    assert.equal(records.length, 1);
  }
  for (const declaration of ["export declare const value: Unknown;",
    "@dec declare class C {}", "@dec export declare class C {}",
    "class D { declare field: Unknown; }"]) {
    assert.equal(check(`${member} declare namespace Named { ${declaration} }`, "ordinary.ts").length, 1);
  }
  assert.equal(check(`${member} namespace Ordinary { declare const value: Unknown; }`, "ordinary.ts").length, 1);
});

test("modifier checks skip earlier comments in files with many declarations", () => {
  const classes = Array.from({ length: 128 }, (_, index) =>
    `/** documented */ declare /* modifier trivia */ abstract class C${index} {}`
  );
  const raw = Buffer.from(["interface I { good: Unknown }", ...classes].join("\n"));
  let commentReads = 0;
  const countedOxc = {
    visitorKeys: oxc.visitorKeys,
    parseSync(filename, source, options) {
      const parsed = oxc.parseSync(filename, source, options);
      const comments = new Proxy(parsed.comments, {
        get(array, key) {
          if (typeof key === "string" && /^[0-9]+$/u.test(key)) commentReads++;
          return Reflect.get(array, key);
        },
      });
      return { program: parsed.program, errors: parsed.errors, comments };
    },
  };
  const result = projectOxcInterfaceMembers(countedOxc, "ordinary.ts", raw);
  assert.equal(result.status, "accepted");
  assert.equal(result.interfaceMembers.length, 1);
  const maxPerHeader = Math.ceil(Math.log2(classes.length * 2)) + 4;
  assert.ok(commentReads <= classes.length * maxPerHeader, `Comment reads: ${commentReads}`);
});

test("quoted modules require a native ambient scope, including empty modules", () => {
  const member = "interface I { good: Unknown }";
  for (const declaration of ['module "external" {}', 'module "external";',
    'namespace N { module "external" {} }', 'export module "external" {}']) {
    const source = `${member} ${declaration}`;
    for (const project of projectors) {
      const result = project("ordinary.ts", Buffer.from(source));
      assert.equal(result.status, "native_rejected", declaration);
      assert.deepEqual(result.interfaceMembers, []);
    }
    checkNativeSyntax("ordinary.ts", source, "native_rejected");
  }
  for (const [filename, declaration] of [
    ["ordinary.ts", 'declare module "external" {}'],
    ["ordinary.ts", 'declare namespace N { module "external" {} }'],
    ["ambient.d.ts", 'module "external" {}'], ["ambient.d.mts", 'module "external";'],
    ["ordinary.ts", "module Normal { using resource = missing; }"],
  ]) {
    const source = `${member} ${declaration}`;
    assert.equal(check(source, filename).length, 1);
  }
});

test("await using follows native module, function and namespace parser contexts", () => {
  const member = "interface I { good: Unknown }";
  const declarations = ["await using resource = missing;", "{ await using resource = missing; }",
    "for (await using resource of missing) {}", "for (await using resource = missing; ; ) {}"];
  for (const declaration of declarations) {
    for (const [filename, body] of [
      ["ordinary.cts", declaration], ["ordinary.cts", `export {}; ${declaration}`],
      ["ordinary.ts", `function f() { ${declaration} }`],
      ["ordinary.tsx", `const f = () => { ${declaration} };`],
      ["ordinary.mts", `class C { f() { ${declaration} } }`],
      ["ordinary.ts", `namespace N { ${declaration} }`],
      ["ordinary.cts", `async function f() { namespace N { ${declaration} } }`],
    ]) {
      const source = `${member} ${body}`;
      for (const project of projectors) {
        const result = project(filename, Buffer.from(source));
        assert.equal(result.status, "native_rejected", `${filename}: ${body}`);
        assert.deepEqual(result.interfaceMembers, []);
      }
      checkNativeSyntax(filename, source, "native_rejected");
    }
    for (const [filename, body] of [
      ...["ts", "tsx", "mts"].map((suffix) => [`ordinary.${suffix}`, declaration]),
      ["ordinary.cts", `async function f() { ${declaration} }`],
      ["ordinary.cts", `const f = async () => { ${declaration} };`],
      ["ordinary.cts", `class C { async f() { ${declaration} } }`],
      ["ordinary.cts", `class C { static { ${declaration} } }`],
    ]) {
      const source = `${member} ${body}`;
      assert.equal(check(source, filename).length, 1);
    }
  }
});

test("malformed member grammar and broken file tails refuse every row", () => {
  const members = [
    "static x: T;", "private x: T;", "public f(): T;", "protected x: T;", "abstract f(): T;",
    "declare x: T;", "override x: T;", "async f(): T;", "readonly f(): T;", "readonly readonly x: T;",
    "x: T = 1;", "f(): T {}", "[x: string = 'x']: T;", "[x: string, y: number]: T;",
    "[x?: string]: T;", "[...x: string[]]: T;", "[readonly x: string]: T;", "[x: string];",
    "f(...x: T[], y: U): V;", "f(...x?: T[]): V;", "f(...x: T[] = []): V;", "set value(x: T): U;",
    "@dec x: T;", "f<T,,>(): T;",
    "[x: string,]: T;", "new(this: I): I;", "[x: 'literal']: T;", "[x: boolean]: T;",
    "[x: bigint]: T;", "[x: unknown]: T;", "[x: never]: T;", "[x: void]: T;", "[x: object]: T;",
    "[x: undefined]: T;", "[x: null]: T;", "[x: this]: T;",
    "get value(x: T): U;", "set value();", "set value(x: T, y: U);", "set value(x?: T);",
    "set value(...x: T[]);", "set value(this: T);",
    "method(x?: T, y: U): V;", "method(x?: T = 1): V;",
    "(x?: T, y: U): V;", "new(x?: T, y: U): V;", "p: (x?: T, y: U) => V;",
  ];
  const sources = members.flatMap((member) => [
    `interface I { good: T; ${member} }`,
    `interface I { good: T; nested: { ${member} } }`,
  ]);
  sources.push("interface I { good: T } const tail = ;", "interface I { get x(): T; bad: T = 1; }");
  for (const source of sources) {
    for (const project of projectors) {
      const result = project("bad.ts", Buffer.from(source));
      assert.equal(result.status, "native_rejected", `${source}: ${JSON.stringify(result)}`);
      assert.deepEqual(result.interfaceMembers, []);
      assert.ok(result.diagnostics.length);
    }
  }
  for (const project of projectors) {
    for (const [name, raw] of [["bad.ts", Buffer.from([0xff])], ["bad.js", Buffer.from("interface I { good: T }")]]) {
      assert.equal(project(name, raw).status, "native_rejected");
      assert.deepEqual(project(name, raw).interfaceMembers, []);
    }
  }
});

test("readonly accessors refuse the whole file, including nested and unprojected type literals", () => {
  for (const accessor of ["readonly get x(): T;", "readonly /* modifier */ set x(value: T);",
    "\\u0072eadonly get x(): T;", "\\u0072eadonly set x(value: T);"]) {
    for (const source of [
      `interface I { good: T; ${accessor} }`,
      `interface I { good: T; p: { ${accessor} }; }`,
      `interface I { get valid(): T; p: { ${accessor} }; }`,
      `interface I { get valid(): T; } type Unprojected = { ${accessor} };`,
      `type Unprojected = { ${accessor} }; interface I { get valid(): T; }`,
    ]) {
      for (const project of projectors) {
        const result = project("bad.ts", Buffer.from(source));
        assert.equal(result.status, "native_rejected", `${source}: ${JSON.stringify(result)}`);
        assert.deepEqual(result.interfaceMembers, []);
        assert.ok(result.diagnostics.length);
      }
    }
  }
  const source = "interface I { good: T; p: { /** readonly */ get /* readonly */ readonly(): T; " +
    "set /* readonly */ readonly(value: T); get [readonly](): T; }; }";
  assert.equal(check(source).length, 2);
});

test("type member parameter and accessor grammar follows native admission, including ambient rest commas", () => {
  for (const member of ["f(public x: T): T;", "f(private x: T): T;", "f(protected x: T): T;",
    "f(readonly x: T): T;", "f(x: T, this: I): T;", "f(...x: T[],): T;",
    "(public x: T): T;", "new(public x: T): I;", "(x: T, this: I): T;",
    "(...x: T[],): T;", "new(...x: T[],): I;", "get x<T>(): T;", "set x<T>(value: T);"]) {
    for (const source of [`interface I { good: T; ${member} }`, `interface I { good: T; p: { ${member} }; }`]) {
      for (const project of projectors) {
        const result = project("bad.ts", Buffer.from(source));
        assert.equal(result.status, "native_rejected", `${source}: ${JSON.stringify(result)}`);
        assert.deepEqual(result.interfaceMembers, []);
        assert.ok(result.diagnostics.length);
      }
    }
  }
  const body = "{ f(...x: T[],): T; (...x: T[],): T; new(...x: T[],): I; p: { f(...x: T[],): T; }; }";
  assert.equal(check(`interface I ${body}`, "ambient.d.ts").length, 4);
  assert.equal(check(`declare interface I ${body}`).length, 4);
  assert.equal(check(`declare namespace N { interface I ${body} }`).length, 4);
  assert.equal(check("interface I { f(this: I, x: T,): T; (this: I,): T; f(...x: T[]): T; }").length, 3);
});

test("newline readonly accessors refuse split signatures but preserve explicit property separators", () => {
  for (const accessor of ["get x(): T;", "set x(value: T);"]) {
    for (const prefix of ["readonly\n", "readonly\r\n", "readonly /*\n*/ ", "readonly // comment\n",
      "\\u0072eadonly\n", "readonl\\u0079\n"]) {
      for (const source of [
        `interface I { good: T; ${prefix}${accessor} }`,
        `interface I { good: T; nested: { ${prefix}${accessor} } }`,
        `interface I { get valid(): T; } type Unprojected = { ${prefix}${accessor} };`,
      ]) {
        for (const project of projectors) {
          const result = project("bad.ts", Buffer.from(source));
          assert.equal(result.status, "native_rejected", `${source}: ${JSON.stringify(result)}`);
          assert.deepEqual(result.interfaceMembers, []);
          assert.ok(result.diagnostics.length);
        }
      }
    }
    for (const property of ["readonly;", "readonly,", "readonly /* separator */ ;", "readonly /* separator */ ,",
      "\\u0072eadonly;", "readonly?", "readonly: T", '"readonly"']) {
      assert.equal(check(`interface I { good: T; nested: { ${property}\n${accessor} } }`).length, 2);
      for (const project of projectors) {
        const result = project("direct.ts", Buffer.from(`interface I { ${property}\n${accessor} }`));
        assert.equal(result.status, "unsupported_member");
        assert.deepEqual(result.interfaceMembers, []);
      }
    }
  }
  assert.equal(check('interface I { nested: { readonly\n["get"](): T; } }').length, 1);
});

test("variance is confined to declaration type parameters, not member signatures", () => {
  for (const modifier of ["in", "out", "in out"]) {
    for (const member of [`f<${modifier} T>(): T;`, `<${modifier} T>(): T;`, `new<${modifier} T>(): T;`,
      `p: <${modifier} T>() => T;`, `p: new<${modifier} T>() => T;`]) {
      for (const source of [`interface I { good: T; ${member} }`, `interface I { good: T; nested: { ${member} } }`]) {
        for (const project of projectors) {
          const result = project("bad.ts", Buffer.from(source));
          assert.equal(result.status, "native_rejected", `${source}: ${JSON.stringify(result)}`);
          assert.deepEqual(result.interfaceMembers, []);
          assert.ok(result.diagnostics.length);
        }
      }
    }
  }
  const source = "interface Consumer<in T> { consume(value: T): void; } interface Producer<out T> { value: T; } " +
    "type Mapper<in T, out U> = (value: T) => U; class C<in out T> {} " +
    "interface I<T> { f<const U>(value: U): T; new<const U>(): I<T>; <const U>(value: U): T; " +
    "p: <const U>(value: U) => T; f<out>(): out; }";
  assert.equal(check(source).length, 7);
});

test("the older Oxc rehearsal labels explicit native grammar restrictions after parsing", () => {
  for (const member of ["[key: boolean]: T;", "[key: 'literal']: T;", "get value(x: T): U;", "set value();",
    "method(x?: T, y: U): V;", "readonly get value(): T;", "readonly set value(x: T);",
    "readonly\nget value(): T;", "f<in T>(): T;", "f<out T>(): T;", "new<in T>(): T;"]) {
    const source = `interface I { good: T; ${member} }`;
    assert.deepEqual(oxc.parseSync("native.ts", source, { astType: "ts" }).errors, [], member);
    const result = projectOxcInterfaceMembers(oxc, "native.ts", Buffer.from(source));
    assert.equal(result.status, "native_rejected");
    assert.equal(result.diagnostics[0].code, "native_0159_projection_grammar");
    assert.deepEqual(result.interfaceMembers, []);
  }
  for (const [filename, declaration] of [
    ["native.ts", "@dec abstract declare class C {}"],
    ["native.ts", 'module "external" {}'],
    ["native.cts", "await using resource = missing;"],
  ]) {
    const source = `interface I { good: T } ${declaration}`;
    assert.deepEqual(oxc.parseSync(filename, source, { astType: "ts" }).errors, [], declaration);
    const result = projectOxcInterfaceMembers(oxc, filename, Buffer.from(source));
    assert.equal(result.status, "native_rejected");
    assert.equal(result.diagnostics[0].code, "native_0159_projection_grammar");
    assert.deepEqual(result.interfaceMembers, []);
  }
  for (const type of ["string", "number", "symbol", "any", "Key", "intrinsic", "string | number", "('literal')", "`prefix${string}`"]) {
    assert.equal(check(`interface I { [key: ${type}]: T; }`).length, 1, type);
  }
  assert.equal(check("interface I { x: T } class C { static [key: string]: T }").length, 1);
  assert.equal(check("interface I { f(this: I, x?: T, y: U = 1, ...rest: V[]): T; }").length, 1);
});

test("valid direct interface accessors are explicit unsupported outcomes with no partial rows", () => {
  for (const member of ["get value(): T;", "set value(x: T);"]) {
    const raw = Buffer.from(`interface I { good: T; ${member} }`);
    const reference = projectTypeScriptInterfaceMembers(ts, "accessor.ts", raw);
    assert.equal(reference.status, "unsupported_member");
    assert.deepEqual(reference.interfaceMembers, []);
    assert.deepEqual(projectOxcInterfaceMembers(oxc, "accessor.ts", raw), reference);
    if (nativeProbe) assert.deepEqual(projectNativeInterfaceMembers(nativeProbe, "accessor.ts", raw), reference);
  }
  assert.equal(check("interface I { p: { get value(): T; set value(x:T); } }").length, 1);
});

const hash = (value) => createHash("sha256").update(value).digest("hex");
const inventory = (sources) => hash(sources.map(({ source, raw }) => `${JSON.stringify(source)}\t${hash(raw)}\n`).join(""));

test("native process admission rejects partial output, crashes and missing diagnostics", () => {
  const raw = Buffer.from("\uFEFF// 🦀\r\ninterface Empty {}\r\n");
  const accepted = { status: "accepted", diagnostics: [], interfaceMembers: [] };
  const reply = (result) => projectNativeInterfaceMembers("probe", "source.tsx", raw, (command, args, options) => {
    assert.equal(command, "probe");
    assert.deepEqual(args, ["--interface-members", "--stdin", "source.tsx"]);
    assert.equal(options.input, raw);
    return result;
  });
  assert.deepEqual(reply({ status: 0, stderr: "", stdout: JSON.stringify(accepted) }), accepted);
  assert.equal(reply({ status: 2, stderr: "syntax refused", stdout: "" }).status, "native_rejected");
  for (const result of [
    { status: 2, stderr: "syntax refused", stdout: JSON.stringify(accepted) },
    { status: 2, stderr: "", stdout: "" },
    { status: 1, stderr: "crashed", stdout: "" },
    { status: null, signal: "SIGKILL", stderr: "", stdout: "" },
    { status: 0, stderr: "unexpected diagnostic", stdout: JSON.stringify(accepted) },
    { status: 0, stderr: "", stdout: "not json" },
    { error: new Error("spawn failed") },
  ]) assert.throws(() => reply(result));
});

test("the exact comparison catches occurrence, field, order and admission changes in each file", () => {
  const sources = [
    { source: "a.ts", raw: Buffer.from("interface I { readonly x?: T; f(): U; }") },
    { source: "zero.ts", raw: Buffer.from("interface Empty {}") },
  ];
  const pin = inventory(sources);
  const candidate = (source, raw) => projectOxcInterfaceMembers(oxc, source, raw);
  const baseline = compareInterfaceMemberSources(ts, sources, pin, candidate);
  assert.deepEqual(baseline.summary, { files: 2, exactFiles: 2, filesWithMembers: 1, members: 2, disagreements: 0,
    byKind: { property: 1, method: 1, call: 0, construct: 0, index: 0 } });
  const mutations = [
    (rows) => { rows.pop(); }, (rows) => { rows.push(structuredClone(rows[0])); }, (rows) => { rows.reverse(); },
    (rows) => { rows[0].kind = "method"; }, (rows) => { rows[0].owner++; }, (rows) => { rows[0].index++; },
    (rows) => { rows[0].span[1]--; }, (rows) => { rows[0].key.raw = "wrong"; },
    (rows) => { rows[0].key.span[0]++; }, (rows) => { rows[0].key.kind = "string"; },
    (rows) => { rows[0].optional = false; }, (rows) => { rows[0].readonly = false; },
    (rows) => { rows[0].typeSpan = null; }, (rows) => { rows[0].unexpected = true; },
  ];
  for (const mutate of mutations) {
    const report = compareInterfaceMemberSources(ts, sources, pin, (source, raw) => {
      const result = candidate(source, raw);
      if (source === "a.ts") mutate(result.interfaceMembers);
      return result;
    });
    assert.equal(report.summary.disagreements, 1);
    assert.equal(report.summary.members, 2, "Candidate disagreement must not shrink the original denominator");
    assert.equal(report.files[0].source, "a.ts");
    assert.ok(report.files[0].disagreement);
    assert.deepEqual(report.files[1].interfaceMembers, []);
  }
  const admission = compareInterfaceMemberSources(ts, sources, pin, () => ({ status: "native_rejected", diagnostics: [], interfaceMembers: [] }));
  assert.equal(admission.summary.disagreements, 2);
  assert.throws(() => compareInterfaceMemberSources(ts, sources.slice(0, 1), pin, candidate), /inventory differs/u);
  assert.throws(() => compareInterfaceMemberSources(ts, [], pin, candidate), /No TypeScript/u);
  assert.throws(() => compareInterfaceMemberSources(ts, [sources[0], sources[0]], pin, candidate), /Duplicate/u);
  assert.throws(() => compareInterfaceMemberSources(ts, [...sources].reverse(), pin, candidate), /sorted/u);
  const broken = [{ source: "broken.ts", raw: Buffer.from("interface I { x: T = 1; }") }];
  assert.equal(compareInterfaceMemberSources(ts, broken, inventory(broken), candidate).summary.disagreements, 1,
    "Matching refusals must not qualify an original source file");
});
