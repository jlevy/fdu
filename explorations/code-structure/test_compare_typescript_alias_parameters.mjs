import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { projectAliasBindings } from "./collect_typescript_alias_binding_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import { compareAliasParameterCorpus, projectOxcAliasParameters } from "./compare_typescript_alias_parameters.mjs";

const ts = loadTypeScript(process.env.TYPESCRIPT_DIR);
const oxc = await loadOxc(process.env.OXC_DIR);
assert.equal(process.version, "v24.18.0");

function check(source, labels, filename = "parameters.ts") {
  const raw = Buffer.from(source);
  const candidate = projectOxcAliasParameters(oxc, filename, raw);
  const oracle = projectAliasBindings(ts, filename, raw);
  assert.equal(candidate.status, "accepted", source);
  assert.equal(oracle.status, "observed", source);
  assert.deepEqual(candidate.references.map(({ rootBinding: _root, ...reference }) => reference),
    oracle.references.map(({ bindings: _bindings, ...reference }) => reference));
  assert.deepEqual(candidate.references.map(({ rootBinding }) => rootBinding.outcome === "alias_type_parameter"), labels, source);
  for (let index = 0; index < candidate.references.length; index++) {
    const reference = candidate.references[index];
    const root = oracle.references[index].bindings[0];
    assert.deepEqual(reference.rootBinding, root.outcome === "alias_type_parameter" ? root
      : { ...reference.name.parts[0], outcome: "other_binding" }, `${source}: reference ${index}`);
  }
  return candidate;
}

test("alias generic names retain their own declaration identities without importing compiler facts", () => {
  for (const filename of ["parameters.ts", "parameters.tsx", "parameters.mts", "parameters.cts", "parameters.d.ts"]) {
    check("interface Outside {} type A<T, U> = T | Pair<T, U> | Outside; type B<T> = T;", [true, false, true, true, false, true], filename);
  }
  check("function f<T>() { type A<U> = T | U; } type B = Missing;", [false, true, false]);
  check("type A<T> = T; type A<T> = T;", [true, true]);
  check("type A<__proto__, constructor> = __proto__ | constructor;", [true, true]);
  check('import type { T } from "absent"; type A<T> = T; type B = T;', [true, false]);
  check('type A<T extends Ignore = AlsoIgnore> = import("absent").Member<T> | typeof value<T>;', [true, true]);
  check("type A<T> = { T: T; [key: string]: T; readonly [Symbol.iterator]: T };", [true, true, true]);
});

test("mapped and infer bindings shadow only their respective type scopes", () => {
  const cases = [
    ["type A<T> = { [T in keyof T as T]: T } | T;", [false, false, false, true]],
    ["type A<T> = { [K in keyof T as K]: T };", [true, false, true]],
    ["type A<T> = T extends infer T ? T : T;", [true, false, true]],
    ["type A<T> = T extends infer T extends T ? T : T;", [true, false, false, true]],
    ["type A<T> = T extends [infer T, T] ? T : T;", [true, true, false, true]],
    ["type A<T> = T extends (T extends infer T ? T : T) ? T : T;", [true, true, false, true, true, true]],
    ["type A<T> = T extends ((infer T) extends string ? unknown : never) ? T : T;", [true, false, true]],
    ["type A<T> = T extends (string extends infer X ? infer T : never) ? T : T;", [true, false, true]],
    ["type A<T> = T extends (string extends infer X ? unknown : infer T) ? T : T;", [true, false, true]],
    ["type A<T> = T extends (() => infer T) ? T : T;", [true, false, true]],
    ["type A<T> = T extends { [K in T]: infer T } ? T : T;", [true, true, false, true]],
    ["type A<T> = T extends (infer U extends infer T) ? T : T;", [true, false, true]],
    ["type A<T> = T extends infer U extends (T extends infer T ? T : T) ? T | U : T;", [true, true, false, true, true, false, true]],
    // Parser admission is separate from semantic validity: even a misplaced infer
    // declaration has a local parameter scope for its own constraint.
    ["type A<T> = infer T extends T;", [false]],
  ];
  for (const [source, labels] of cases) check(source, labels);
});

test("function, constructor, method and call generics shadow alias parameters in constraints and uses", () => {
  check("type A<T> = <T extends T = T>(x:T)=>T;", [false, false, false, false]);
  check("type A<T> = new<T>(x:T)=>T;", [false, false]);
  check("type A<T> = { f<T extends T = T>(x:T): T; new<T>(x:T): T; <T>(x:T): T; (x:T): T };",
    [false, false, false, false, false, false, false, false, true, true]);
  check("type A<T> = <U extends T>() => U | T;", [true, false, true]);
  check("type A<T> = <U extends T, T=U>()=>T | U;", [false, false, false, false]);
  check("type A<T> = { f(T: T): T; new(T: T): T; (T: T): T };", [true, true, true, true, true, true]);
  check("type A<T> = T extends <T>()=>infer T ? T : T;", [true, false, true]);
});

test("qualified roots keep namespace lookup and mixed source imports outside this parameter projection", () => {
  check("namespace T { export interface X {} } type A<T> = T | T.X;", [true, false]);
  check("type A<T> = T | T.X;", [true, false]);
  for (const imported of ['import * as N from "absent";', 'import { N } from "absent";', 'import N = require("absent");']) {
    check(`${imported} namespace N { export interface X {} } type A<N> = N | N.X; type B = N.X;`, [true, false, false]);
  }
});

test("escaped names, modifiers, duplicate declarations and source encodings keep exact byte identities", () => {
  const source = String.raw`// 🦀
type A<in out \u0054 extends Bound = Default, T = number> = T;
`.replace(/\n/gu, "\r\n");
  const report = check(source, [true]);
  const raw = Buffer.from(source);
  const declarations = report.references[0].rootBinding.declarations;
  assert.equal(declarations.length, 2, "The invalid duplicate parameter observation must not collapse declarations");
  assert.deepEqual(declarations.map(({ name }) => name.start), [raw.indexOf(String.raw`\u0054`), raw.indexOf("T = number")]);
  assert.ok(declarations.every(({ aliasOwner }) => aliasOwner === raw.indexOf("A<")));
  check(String.raw`type A<\u0054> = \u0054;`, [true]);
  check("\uFEFFtype A<T> = T;", [true]);
});

test("unqualified expression scopes fail explicitly and zero-reference files retain a real zero", () => {
  const source = "// 🦀\ntype A<T> = { [(() => { type B = T; return key; })()]: T };";
  const report = projectOxcAliasParameters(oxc, "scope.ts", Buffer.from(source));
  assert.equal(report.status, "unsupported_scope");
  assert.deepEqual(report.references, []);
  assert.equal(report.diagnostics[0].start, Buffer.from(source).indexOf("() =>"));
  for (const [filename, raw] of [["bad.ts", Buffer.from("type A<T> = T; type Broken = ;")], ["bad.ts", Buffer.from([0xff])], ["bad.js", Buffer.from("type A<T> = T;")]]) {
    assert.equal(projectOxcAliasParameters(oxc, filename, raw).status, "native_rejected");
  }
  assert.equal(projectOxcAliasParameters(oxc, "zero.ts", Buffer.from("type A<T> = string;")).references.length, 0);
});

test("corpus comparison preserves every root and the other compiler outcomes and catches tampering", (t) => {
  const work = mkdtempSync(join(tmpdir(), "fdu-alias-parameters-"));
  t.after(() => rmSync(work, { recursive: true, force: true }));
  const hash = (raw) => createHash("sha256").update(raw).digest("hex");
  const files = [["a.ts", "type A<T> = T | Other;"], ["zero.ts", "type Zero = string;"]].map(([source, text]) => {
    const raw = Buffer.from(text);
    writeFileAtomicSync(join(work, source), raw);
    return { source, bytes: raw.length, sha256: hash(raw), ...projectAliasBindings(ts, source, raw) };
  });
  const pin = hash(files.map(({ source, sha256 }) => `${JSON.stringify(source)}\t${sha256}\n`).join(""));
  const oracle = {
    schema: 1, projection: "typescript-alias-compiler-bindings", sourceManifestSha256: pin,
    oracle: { typescript: ts.version, node: process.version }, expectation: "positive_references",
    summary: { files: 2, observedFiles: 2, references: 2 }, files,
  };
  const result = compareAliasParameterCorpus(oxc, work, pin, oracle);
  assert.deepEqual(result.summary, {
    files: 2, exactFiles: 2, references: 2, roots: 2, aliasParameters: 1, otherBindings: 1,
    disagreements: 0, otherRootOutcomes: { unavailable: 1 },
  });
  assert.deepEqual(result.files[0].references.map(({ compilerBindings }) => compilerBindings), files[0].references.map(({ bindings }) => bindings));
  for (const mutate of [
    (copy) => copy.files.pop(),
    (copy) => { copy.files[0].references[0].owner++; },
    (copy) => { copy.files[0].references[0].bindings[0].start++; },
    (copy) => { copy.summary.references++; },
    (copy) => { copy.summary.observedFiles--; },
    (copy) => { copy.expectation = "zero_references"; },
  ]) {
    const copy = structuredClone(oracle); mutate(copy);
    assert.throws(() => compareAliasParameterCorpus(oxc, work, pin, copy), assert.AssertionError);
  }
  const wrongOwner = structuredClone(oracle);
  wrongOwner.files[0].references[0].bindings[0].declarations[0].aliasOwner++;
  assert.equal(compareAliasParameterCorpus(oxc, work, pin, wrongOwner).summary.disagreements, 1);
  const wrongCandidate = { parseSync: (...args) => {
    const parsed = oxc.parseSync(...args);
    if (parsed.program.body[0].typeParameters) parsed.program.body[0].typeParameters.params[0].name.name = "Wrong";
    return parsed;
  } };
  const disagreement = compareAliasParameterCorpus(wrongCandidate, work, pin, oracle);
  assert.equal(disagreement.summary.references, 2);
  assert.equal(disagreement.summary.disagreements, 1);
  assert.equal(disagreement.files[0].references[0].rootBinding.outcome, "other_binding");
  writeFileAtomicSync(join(work, "a.ts"), "type A<T> = Changed;");
  assert.throws(() => compareAliasParameterCorpus(oxc, work, pin, oracle), /original bytes differ/u);
});
