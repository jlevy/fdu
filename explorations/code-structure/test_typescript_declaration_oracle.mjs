// Optional, no-build controls for the second declaration frontend.
// node test_typescript_declaration_oracle.mjs TYPESCRIPT_PACKAGE_DIRECTORY [JAVASCRIPT_PROBE [--swc-next]]
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import {
  loadTypeScript, projectDeclarations, projectEntities, projectImports, projectMemberKeys, projectMembers,
  projectParameterProperties,
} from "./collect_typescript_declaration_oracle.mjs";
import { compareSource as compareEntityPair } from "./native-frontends/entity-pair.mjs";

const [packageDirectory, nativeProbe, swcNext] = process.argv.slice(2);
assert.ok(swcNext === undefined || swcNext === "--swc-next", "expected optional --swc-next");
assert.ok(!swcNext || nativeProbe, "--swc-next requires the optional native executable");
const ts = loadTypeScript(packageDirectory);
let checked = 0;

// These labels locate source spellings, independently of either frontend's AST.
function fact(source, spelling, { name = spelling, occurrence = 0, role = "implementation", group } = {}) {
  const raw = Buffer.from(source);
  let start = -1;
  for (let index = 0; index <= occurrence; index++) {
    start = raw.indexOf(spelling, start + 1);
    assert.ok(start >= 0, `missing labelled spelling ${spelling}, occurrence ${index}`);
  }
  return { kind: "function", name, start, end: start + Buffer.byteLength(spelling), group: group ?? start, role };
}

function check(filename, source, declarations) {
  const result = projectDeclarations(ts, filename, Buffer.from(source));
  assert.deepEqual(result, { status: "accepted", diagnostics: [], declarations }, filename);
  checked++;
}

const asyncSource = [
  "// 𐐀 🦀",
  'export async function fetchData() { return await /`text`/.test("x"); }',
  "function outer() { async function nested() {} const local = function expression() {}; }",
  "export default async function namedDefault() {}",
  "export function* iterate() { yield 1; }",
].join("\r\n");
check("async.js", asyncSource,
  ["fetchData", "outer", "namedDefault", "iterate"].map((name) => fact(asyncSource, name)));

const overloads = [
  "export function convert(x: string): string;",
  "export function convert(x: number): number;",
  "export function convert(x: unknown) { return x; }",
  "const boundary = 1;",
  "declare function convert(x: boolean): boolean;",
  "function convert(x: boolean) { return x; }",
].join("\n");
const firstGroup = fact(overloads, "convert").start;
const secondGroup = fact(overloads, "convert", { occurrence: 3 }).start;
check("overloads.ts", overloads, [
  fact(overloads, "convert", { occurrence: 0, role: "signature", group: firstGroup }),
  fact(overloads, "convert", { occurrence: 1, role: "signature", group: firstGroup }),
  fact(overloads, "convert", { occurrence: 2, group: firstGroup }),
  fact(overloads, "convert", { occurrence: 3, role: "signature", group: secondGroup }),
  fact(overloads, "convert", { occurrence: 4, group: secondGroup }),
]);

const arrows = [
  "export const choose = <T,>(x: T) => x, second = <U extends object>(x: U) => x;",
  "const wrapped = (<T,>(x: T) => x);",
  "const ordinary = (x: number) => x;",
  "namespace Nested { export const inner = <T,>(x: T) => x; }",
  "class Container { method() { function local() {} } }",
  "export default function() {}",
].join("\n");
const arrow = (source, name) => {
  const { start, end } = fact(source, name);
  return { kind: "generic_arrow", name, start, end };
};
check("arrows.ts", arrows, [arrow(arrows, "choose"), arrow(arrows, "second")]);

const escaped = "// 🦀\nfunction \\u0066() {}\nfunction 𐐀name() {}";
check("unicode.mjs", escaped, [fact(escaped, "\\u0066", { name: "f" }), fact(escaped, "𐐀name")]);
const asi = "async\nfunction later() {}";
check("asi.cjs", asi, [fact(asi, "later")]);

const generic = "const identity = <T>(x: T) => x;";
check("generic.ts", generic, [arrow(generic, "identity")]);
const jsx = "const view = <T,>(x: T) => <section>{x}</section>;";
check("view.tsx", jsx, [arrow(jsx, "view")]);
for (const [filename, source] of [
  ["generic.tsx", generic],
  ["view.ts", jsx],
  ["typed.js", "function typed(x: number) {}"],
  ["broken.ts", "function before() {}\nfunction broken("],
]) {
  const result = projectDeclarations(ts, filename, Buffer.from(source));
  assert.equal(result.status, "native_rejected", filename);
  assert.ok(result.diagnostics.length > 0, filename);
  assert.deepEqual(result.declarations, [], "never project the recovered AST after a syntax error");
  checked++;
}

// TypeScript deliberately permits JSX in .js; this differs from the Oxc filename
// default. Acceptance means this frontend's syntactic gate, not universal validity.
const jsJsx = "const markup = <div/>; function after() {}";
check("jsx-in-js.js", jsJsx, [fact(jsJsx, "after")]);

const fixture = new URL("./fixtures/oracle.tsx", import.meta.url);
const source = readFileSync(fixture, "utf8");
// The first spelling is documentation in the fixture's opening comment.
const group = fact(source, "𐐀name", { occurrence: 1 }).start;
const expected = [
  fact(source, "𐐀name", { occurrence: 1, role: "signature", group }),
  fact(source, "𐐀name", { occurrence: 2, role: "signature", group }),
  fact(source, "𐐀name", { occurrence: 3, group }),
  arrow(source, "identity"),
];
check("oracle.tsx", source, expected);

for (const extension of ["js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts"]) {
  check(`empty.${extension}`, "// no declarations", []);
}
const invalidUtf8 = projectDeclarations(ts, "invalid.ts", Buffer.from([0xff]));
assert.equal(invalidUtf8.status, "native_rejected");
assert.deepEqual(invalidUtf8.declarations, []);
assert.throws(() => projectDeclarations(ts, "unknown.txt", Buffer.from("")), /Unsupported source extension/u);

const importsSource = [
  "// 𐐀 🦀",
  "import type { Foo } from './input.ts';",
  "import { type Bar, baz } from './mixed.js';",
  "export type { Foo } from './types.ts';",
  'export * as outputs from "./forward.js";',
  "const direct = import(('./mod\\u002ejs'));",
  "const nested = import(import('./nested.js'));",
  "const unknown = import(name);",
  "const template = import(\x60./template.js\x60);",
  "const commonjs = require('./common.cjs');",
  "type Remote = import('./type.ts').Foo;",
  "import old = require('./legacy');",
  "export { direct };",
].join("\r\n");
function importFact(source, kind, raw, specifier, statementTypeOnly = false) {
  const start = Buffer.from(source).indexOf(raw);
  assert.ok(start >= 0, raw);
  return { kind, start, end: start + Buffer.byteLength(raw), raw, specifier, statementTypeOnly };
}
const imports = [
  ["static_import", "'./input.ts'", "./input.ts", true],
  ["static_import", "'./mixed.js'", "./mixed.js"],
  ["export_from", "'./types.ts'", "./types.ts", true],
  ["export_from", '"./forward.js"', "./forward.js"],
  ["dynamic_import", "'./mod\\u002ejs'", "./mod.js"],
  ["dynamic_import", "'./nested.js'", "./nested.js"],
].map((label) => importFact(importsSource, ...label));
assert.deepEqual(projectImports(ts, "imports.ts", Buffer.from(importsSource)), {
  status: "accepted", diagnostics: [], imports,
});
const jsxImport = "const markup = <div>{import('./lazy.js')}</div>;";
assert.deepEqual(projectImports(ts, "jsx-import.js", Buffer.from(jsxImport)), {
  status: "accepted", diagnostics: [],
  imports: [importFact(jsxImport, "dynamic_import", "'./lazy.js'", "./lazy.js")],
});
const malformedImports = projectImports(ts, "broken.ts", Buffer.from("import './before'; function broken("));
assert.equal(malformedImports.status, "native_rejected");
assert.ok(malformedImports.diagnostics.length > 0);
assert.deepEqual(malformedImports.imports, []);
const invalidImportUtf8 = projectImports(ts, "invalid.js", Buffer.from([0xff]));
assert.equal(invalidImportUtf8.status, "native_rejected");
assert.deepEqual(invalidImportUtf8.imports, []);
assert.throws(() => projectImports(ts, "unknown.txt", Buffer.from("")), /Unsupported source extension/u);

const surrogateFixture = new URL("./native-frontends/fixtures/javascript-import-surrogates.cjs", import.meta.url);
const surrogateBytes = readFileSync(surrogateFixture);
const surrogateSource = surrogateBytes.toString("utf8");
const expectedSurrogates = [
  importFact(
    surrogateSource, "dynamic_import", String.raw`"./left\uD800😀\uDC00-tail.js"`, "./left\uD800😀\uDC00-tail.js",
  ),
  importFact(
    surrogateSource, "dynamic_import", String.raw`"./literal\\ud800.js"`, String.raw`./literal\ud800.js`,
  ),
];
assert.deepEqual(projectImports(ts, "imports.cjs", surrogateBytes), {
  status: "accepted", diagnostics: [], imports: expectedSurrogates,
});

const entityFixture = new URL("./native-frontends/fixtures/javascript-entities.ts", import.meta.url);
const entitySource = readFileSync(entityFixture, "utf8").replace(/\r?\n/gu, "\r\n");
const entityBytes = Buffer.from(entitySource);
const entitySourceName = "held-out-entities.ts";
const entities = [
  ["function", "ambient"],
  ["function", "overloaded"],
  ["function", "overloaded", null, "overloaded", 1],
  ["interface", "Shape"],
  ["type_alias", "Alias"],
  ["enum", "Choice"],
  ["function", "outer"],
  ["function", String.raw`\u0069nner`, "outer", "inner"],
  ["class", "Local", "outer"],
  ["function", "underMethod", "Local"],
  ["function", "underFunctionExpression", "outer"],
  ["function", "underClassExpression", "outer"],
  ["function", "insideDecorator", "Decorated"],
  ["class", "Decorated"],
  ["function", "𐐀name", "Decorated"],
  ["function", "underAnonymousDefault"],
].map(([kind, spelling, owner = null, name = spelling, occurrence = 0]) => {
  const { start, end } = fact(entitySource, spelling, { occurrence });
  return { kind, name, start, end, owner: owner === null ? null : fact(entitySource, owner).start };
});
assert.deepEqual(projectEntities(ts, entitySourceName, entityBytes), {
  status: "accepted", diagnostics: [], entities,
});
const namedDefault = "export default class Entry { run() { return <div>{() => { function child() {} }}</div>; } }";
const defaultBytes = Buffer.from(namedDefault);
const defaultEntities = [
  { kind: "class", name: "Entry", start: 21, end: 26, owner: null },
  { kind: "function", name: "child", start: 67, end: 72, owner: 21 },
];
assert.deepEqual(projectEntities(ts, "default.js", defaultBytes), {
  status: "accepted", diagnostics: [], entities: defaultEntities,
});

const memberFixture = new URL("./native-frontends/fixtures/javascript-members.ts", import.meta.url);
const memberSource = readFileSync(memberFixture, "utf8").replace(/\r?\n/gu, "\r\n");
const memberBytes = Buffer.from(memberSource);
const memberSourceName = "held-out-members.ts";
const members = [
  ["method", "decoratorMember", "DecoratorClass"],
  ["field", "#heritageField", "HeritageClass"],
  ["constructor", "constructor", "Container"],
  ["constructor", "constructor", "Container", false, 1],
  ["constructor", "constructor", "Container", false, 2],
  ["method", "constructor", "Container", true, 3],
  ["field", "#secret", "Container"],
  ["field", "0x10", "Container", true],
  ["method", "2n", "Container"],
  ["getter", '"state"', "Container"],
  ["setter", '"state"', "Container", false, 1],
  ["method", String.raw`\u0072un`, "Container"],
  ["method", String.raw`\u0072un`, "Container", false, 1],
  ["method", String.raw`\u0072un`, "Container", false, 2],
  ["field", "storage", "Container"],
  ["field", '"static storage"', "Container", true],
  ["method", "computedChild", "InsideComputed"],
  ["method", "blockChild", "InsideStaticBlock", true],
  ["constructor", String.raw`'constr\u0075ctor'`, "QuotedConstructor"],
  ["field", "declaredField", "AmbientClass"],
  ["method", "declaredMethod", "AmbientClass"],
  ["field", "abstractField", "AbstractClass"],
  ["method", "abstractMethod", "AbstractClass"],
  ["method", "nestedMember", "WithinExpression"],
].map(([kind, name, owner, isStatic = false, occurrence = 0]) => {
  const { start, end } = fact(memberSource, name, { occurrence });
  return { kind, name, start, end, owner: fact(memberSource, owner).start, static: isStatic };
});
assert.deepEqual(projectMembers(ts, memberSourceName, memberBytes), {
  status: "accepted", diagnostics: [], members,
});
const defaultMembers = [{ kind: "method", name: "run", start: 29, end: 32, owner: 21, static: false }];
assert.deepEqual(projectMembers(ts, "default.js", defaultBytes), {
  status: "accepted", diagnostics: [], members: defaultMembers,
});

const computedFixture = new URL("./native-frontends/fixtures/javascript-computed-members.tsx", import.meta.url);
const computedSource = readFileSync(computedFixture, "utf8").replace(/\r?\n/gu, "\r\n");
const computedBytes = Buffer.from(computedSource);
const computedSourceName = "held-out-computed.tsx";
const computedMembers = [
  ["method", '(keys["𐐀"] + 1)'],
  ["getter", "getKey", true],
  ["setter", "setKey"],
  ["method", '"constructor"'],
  ["field", "0x10"],
  ["field", "`name-${key}`", true],
  ["field", "autoKey"],
  ["method", "<span />"],
  ["method", "(function () { class Middle { [nestedKey]() {} } return Middle; })()"],
  ["method", "nestedKey", false, "Middle"],
].map(([kind, name, isStatic = false, owner = "Computed"]) => {
  const { start, end } = fact(computedSource, name);
  return { kind, name, start, end, owner: fact(computedSource, owner).start, static: isStatic };
});
const plainComputedFixtureMembers = ["plain", "method"].map((name) => {
  const { start, end } = fact(computedSource, name);
  return { kind: "method", name, start, end, owner: fact(computedSource, "Computed").start, static: false };
});
assert.deepEqual(projectMemberKeys(ts, computedSourceName, computedBytes), {
  status: "accepted", diagnostics: [], members: plainComputedFixtureMembers, computedMembers,
});
const validPrefixInvalidComputed = Buffer.from("class Valid { [key]() {} } class Invalid { [ }");
const refusedKeys = projectMemberKeys(ts, computedSourceName, validPrefixInvalidComputed);
assert.equal(refusedKeys.status, "native_rejected");
assert.ok(refusedKeys.diagnostics.length);
assert.deepEqual(refusedKeys.computedMembers, []);

const propertyFixture = new URL("./native-frontends/fixtures/typescript-parameter-properties.tsx", import.meta.url);
const propertySource = readFileSync(propertyFixture, "utf8").replace(/\r?\n/gu, "\r\n");
const propertyBytes = Buffer.from(propertySource);
const propertySourceName = "held-out-parameter-properties.tsx";
const originalSpan = (spelling, occurrence = 0) => {
  if (spelling === null) return null;
  const { start, end } = fact(propertySource, spelling, { occurrence });
  return [start, end];
};
const parameterProperties = [
  [String.raw`\u0069d`, "Holder", "public", true, true, false, "(string | number)", "(1 + 2)"],
  ["tick", "Holder", null, false, true, false, null, "0x10", 1],
  ["initialized", "Holder", "private", false, false, false, null, '{ emoji: "𐐀", render: <span /> }'],
  ["inferred", "Holder", null, true, false, false, null, String.raw`/\[/u`],
  ["view", "Holder", "protected", true, false, true, "JSX.Element", null],
  ["nested", "Child", "private", true, false, false, "Map<string, string>", "new Map()"],
  ["value", "WithOverloads", "public", false, false, false, "Promise<string>", null, 1, 1],
  ["quoted", "PrivateConstructor", "public", false, false, false, "number[]", "[1]"],
  ["nullable", "ProtectedConstructor", null, true, false, true, "boolean", null],
].map(([name, owner, accessibility, readonly, override, optional, type, defaultValue, nameOccurrence = 0, typeOccurrence = 0]) => {
  const [start, end] = originalSpan(name, nameOccurrence);
  return {
    kind: "parameter_property", name, start, end, owner: originalSpan(owner)[0],
    accessibility, readonly, override, optional, typeSpan: originalSpan(type, typeOccurrence), defaultSpan: originalSpan(defaultValue),
  };
});
assert.deepEqual(projectParameterProperties(ts, propertySourceName, propertyBytes), {
  status: "accepted", diagnostics: [], parameterProperties,
});

const validPropertyPrefix = "class Valid { constructor(public first: number) {} } ";
const invalidMethodProperties = ["*constructor", '["constructor"]'].flatMap((name) =>
  ["public", "private", "protected", "readonly", "override"].map((modifier) =>
    `${name}(${modifier} invalid: number) {}`));
const invalidProperties = [
  [propertySourceName, Buffer.from([0xff])],
  ["source.js", Buffer.from("class Plain { constructor(value) {} }")],
  ...[
    "constructor(public bad: string); constructor(bad: string) {}",
    "static constructor(public notAProperty: string) {}",
    'static "constructor"(plain: number) {}',
    "override constructor(public invalid: number) {}",
    "override constructor(plain: number) {}",
    "@decorateConstructor constructor(public invalid: number) {}",
    "constructor<T>(public invalid: T) {}",
    "constructor(public invalid: number): void {}",
    "async constructor(public invalid: number) {}",
    "readonly constructor(public invalid: number) {}",
    "abstract constructor(public invalid: number) {}",
    "declare constructor(public invalid: number) {}",
    "public protected constructor(public invalid: number) {}",
    "constructor(public invalid?: number, plain: number) {}",
    "constructor(this: Invalid, public invalid: number) {}",
    "constructor(...rest: unknown[], public invalid: number) {}",
    "constructor(public { bad }: { bad: string }) {}",
    "constructor(public ...bad: string[]) {}",
    'constructor(public bad?: string = "bad") {}',
    "constructor(public public duplicate: string) {}",
    "constructor(readonly public misplacedAccess: string) {}",
    "constructor(override protected misplacedOverride: string) {}",
    "constructor(public readonly override misplacedReadonly: string) {}",
    "constructor(readonly constructor: number) {}",
    ...invalidMethodProperties,
  ].map((body) => [propertySourceName, Buffer.from(`${validPropertyPrefix}class Invalid { ${body} }`)]),
  [propertySourceName, Buffer.from(`${validPropertyPrefix}declare class Invalid { constructor(public invalid: number) {} }`)],
  [propertySourceName, Buffer.from(`${validPropertyPrefix}declare namespace Ambient { class Invalid { constructor(public invalid: number) {} } }`)],
  [propertySourceName, Buffer.from(`${validPropertyPrefix}export default class { override constructor(public invalid: number) {} }`)],
  [propertySourceName, Buffer.from(`${validPropertyPrefix}const ignored = class Invalid { override constructor(plain: number) {} };`)],
];
for (const [filename, input] of invalidProperties) {
  const result = projectParameterProperties(ts, filename, input);
  assert.equal(result.status, "native_rejected", input.toString());
  assert.ok(result.diagnostics.length);
  assert.deepEqual(result.parameterProperties, []);
}

const invalidEntityInputs = [Buffer.from([0xff]), Buffer.from("function before() {} const = ;")];
for (const invalid of invalidEntityInputs) {
  const rejected = projectEntities(ts, entitySourceName, invalid);
  assert.equal(rejected.status, "native_rejected");
  assert.ok(rejected.diagnostics.length > 0);
  assert.deepEqual(rejected.entities, []);
}
const invalidMemberInputs = [Buffer.from([0xff]), Buffer.from("class First { method() {} } class Broken { method(")];
for (const invalid of invalidMemberInputs) {
  const rejected = projectMembers(ts, memberSourceName, invalid);
  assert.equal(rejected.status, "native_rejected");
  assert.ok(rejected.diagnostics.length > 0);
  assert.deepEqual(rejected.members, []);
}
if (nativeProbe) {
  const native = spawnSync(nativeProbe, [fileURLToPath(surrogateFixture)], { encoding: "utf8" });
  assert.equal(native.error, undefined);
  assert.equal(native.status, 0, native.stderr);
  const projection = JSON.parse(native.stdout);
  assert.deepEqual(projection.imports, expectedSurrogates);
  assert.deepEqual(projection.declarations, projectDeclarations(ts, "imports.cjs", surrogateBytes).declarations);
  assert.deepEqual(projection.templateRaw, []);

  // The source name selects the dialect. The named path need not exist.
  const absentSourceName = fileURLToPath(new URL("./native-frontends/fixtures/absent-stdin-source.cjs", import.meta.url));
  assert.equal(existsSync(absentSourceName), false);
  const stdinArgs = ["--stdin", absentSourceName];
  const fromStdin = spawnSync(nativeProbe, stdinArgs, { input: surrogateBytes, encoding: "utf8" });
  assert.equal(fromStdin.error, undefined);
  assert.equal(fromStdin.status, 0, fromStdin.stderr);
  assert.deepEqual(JSON.parse(fromStdin.stdout), projection);

  const entitiesArgs = ["--entities", "--stdin", entitySourceName];
  const moduleInScript = Buffer.from('import value from "pkg"; function child() { return value; }');
  assert.equal(projectEntities(ts, "script.cjs", moduleInScript).status, "accepted");
  const refusedScript = spawnSync(nativeProbe, ["--entities", "--stdin", "script.cjs"], {
    input: moduleInScript, encoding: "utf8", timeout: 30_000,
  });
  assert.equal(refusedScript.error, undefined);
  assert.equal(refusedScript.status, 2, refusedScript.stderr);
  assert.equal(refusedScript.stdout, "");
  for (const [filename, input, expectedEntities] of [
    [entitySourceName, entityBytes, entities],
    ["default.js", defaultBytes, defaultEntities],
  ]) {
    const native = spawnSync(nativeProbe, ["--entities", "--stdin", filename], { input, encoding: "utf8" });
    assert.equal(native.error, undefined);
    assert.equal(native.status, 0, native.stderr);
    assert.deepEqual(JSON.parse(native.stdout), { entities: expectedEntities });
  }
  for (const args of [stdinArgs, entitiesArgs]) {
    for (const invalid of invalidEntityInputs) {
      const rejected = spawnSync(nativeProbe, args, { input: invalid, encoding: "utf8" });
      assert.equal(rejected.error, undefined);
      assert.equal(rejected.status, 2, rejected.stderr);
      assert.equal(rejected.stdout, "", "refusing a source must not emit a partial projection");
    }
  }
  const memberArgs = ["--members", "--stdin", memberSourceName];
  for (const [filename, input, expectedMembers] of [
    [memberSourceName, memberBytes, members],
    ["default.js", defaultBytes, defaultMembers],
  ]) {
    const native = spawnSync(nativeProbe, ["--members", "--stdin", filename], { input, encoding: "utf8" });
    assert.equal(native.error, undefined);
    assert.equal(native.status, 0, native.stderr);
    assert.deepEqual(JSON.parse(native.stdout), { members: expectedMembers });
  }
  for (const invalid of invalidMemberInputs) {
    const rejected = spawnSync(nativeProbe, memberArgs, { input: invalid, encoding: "utf8" });
    assert.equal(rejected.error, undefined);
    assert.equal(rejected.status, 2, rejected.stderr);
    assert.equal(rejected.stdout, "", "refusing a source must not emit partial member facts");
  }
  const memberKeyArgs = ["--member-keys", "--stdin", computedSourceName];
  const withKeyExpressions = spawnSync(nativeProbe, memberKeyArgs, {
    input: computedBytes, encoding: "utf8", timeout: 30_000,
  });
  assert.equal(withKeyExpressions.error, undefined);
  assert.equal(withKeyExpressions.status, 0, withKeyExpressions.stderr);
  assert.deepEqual(JSON.parse(withKeyExpressions.stdout), { members: plainComputedFixtureMembers, computedMembers });
  const refusedExpressions = spawnSync(nativeProbe, memberKeyArgs, {
    input: validPrefixInvalidComputed, encoding: "utf8", timeout: 30_000,
  });
  assert.equal(refusedExpressions.error, undefined);
  assert.equal(refusedExpressions.status, 2, refusedExpressions.stderr);
  assert.equal(refusedExpressions.stdout, "");
  const parameters = spawnSync(nativeProbe, ["--parameter-properties", "--stdin", propertySourceName], {
    input: propertyBytes, encoding: "utf8", timeout: 30_000,
  });
  assert.equal(parameters.error, undefined);
  assert.equal(parameters.status, 0, parameters.stderr);
  assert.deepEqual(JSON.parse(parameters.stdout), { parameterProperties });
  for (const [filename, input] of invalidProperties) {
    const rejected = spawnSync(nativeProbe, ["--parameter-properties", "--stdin", filename], {
      input, encoding: "utf8", timeout: 30_000,
    });
    assert.equal(rejected.error, undefined);
    assert.equal(rejected.status, 2, `${input.toString()}\n${rejected.stderr}`);
    assert.equal(rejected.stdout, "");
  }
}

const bomEntities = entities.map(({ start, end, owner, ...row }) => ({
  ...row, start: start + 3, end: end + 3, owner: owner === null ? null : owner + 3,
}));
const entityPairControls = [
  [entitySourceName, entityBytes, entities],
  ["bom-entities.ts", Buffer.concat([Buffer.from("\ufeff"), entityBytes]), bomEntities],
  ...["js", "jsx", "tsx"].map((extension) => [`default.${extension}`, defaultBytes, defaultEntities]),
  ...["js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts"].map((extension) => [
    `empty.${extension}`, Buffer.from("// no named declarations"), [],
  ]),
];
for (const [filename, raw, expected] of entityPairControls) {
  assert.deepEqual(projectEntities(ts, filename, raw), {
    status: "accepted", diagnostics: [], entities: expected,
  }, filename);
  if (swcNext) {
    assert.deepEqual(compareEntityPair(ts, nativeProbe, filename, raw), {
      status: "exact", entities: expected,
    }, filename);
  }
}
if (swcNext) {
  for (const raw of invalidEntityInputs) {
    assert.deepEqual(compareEntityPair(ts, nativeProbe, entitySourceName, raw), { status: "source_refused" });
  }
  console.log(`SWC Next and Oxc entity parity: ${entityPairControls.length} exact source controls and ${invalidEntityInputs.length} whole-source refusals passed.`);
}

const cli = spawnSync(process.execPath, [
  fileURLToPath(new URL("./collect_typescript_declaration_oracle.mjs", import.meta.url)),
  packageDirectory, fileURLToPath(fixture),
], { encoding: "utf8" });
assert.equal(cli.error, undefined);
assert.equal(cli.status, 0, cli.stderr);
assert.equal(cli.stderr, "");
const report = JSON.parse(cli.stdout);
assert.deepEqual(report.oracle, { name: "typescript", version: "5.9.3", diagnostics: "syntactic" });
assert.equal(report.projection, "js-ts-top-level-declarations-v1");
assert.equal(report.bytes, Buffer.byteLength(source));
assert.deepEqual(report.declarations, expected);
assert.equal(Object.hasOwn(report, "imports"), false);
assert.equal(Object.hasOwn(report, "entities"), false);
assert.equal(Object.hasOwn(report, "members"), false);
console.log(`TypeScript 5.9.3 oracle: ${checked} declaration controls, import, entity and member controls, UTF-8/extension rejection, and CLI fixture passed.`);
