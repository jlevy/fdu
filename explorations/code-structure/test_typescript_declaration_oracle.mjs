// Optional, no-build controls for the second declaration frontend.
// node test_typescript_declaration_oracle.mjs TYPESCRIPT_PACKAGE_DIRECTORY
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { loadTypeScript, projectDeclarations } from "./collect_typescript_declaration_oracle.mjs";

const [packageDirectory] = process.argv.slice(2);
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
console.log(`TypeScript 5.9.3 declaration oracle: ${checked} source controls, UTF-8/extension rejection, and CLI fixture passed.`);
