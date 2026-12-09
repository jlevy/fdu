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
import { compareDirectTypeTargetCorpus, projectOxcDirectTypeTargets, projectTypeScriptDirectTypeTargets } from "./compare_typescript_direct_type_targets.mjs";

const ts = loadTypeScript(process.env.TYPESCRIPT_DIR);
const oxc = await loadOxc(process.env.OXC_DIR);
assert.equal(process.version, "v24.18.0");
const kinds = { ClassDeclaration: "class", InterfaceDeclaration: "interface", TypeAliasDeclaration: "type_alias", EnumDeclaration: "enum" };

function check(source, labels, filename = "direct.ts") {
  const raw = Buffer.from(source);
  const candidate = projectOxcDirectTypeTargets(oxc, filename, raw);
  const structural = projectTypeScriptDirectTypeTargets(ts, filename, raw);
  const oracle = projectAliasBindings(ts, filename, raw);
  assert.equal(candidate.status, "accepted", source);
  assert.equal(oracle.status, "observed", source);
  assert.deepEqual(candidate, structural, source);
  assert.deepEqual(candidate.references.map(({ directTarget }) => directTarget.outcome === "linked"
    ? `${directTarget.target.kind}:${directTarget.target.name.text}` : directTarget.reason), labels, source);
  for (let index = 0; index < candidate.references.length; index++) {
    const { directTarget, ...written } = candidate.references[index];
    const { bindings, ...expected } = oracle.references[index];
    assert.deepEqual(written, expected);
    if (directTarget.outcome === "linked") {
      assert.equal(bindings[0].outcome, "in_file_declaration");
      assert.equal(bindings[0].declarations.length, 1);
      const declaration = bindings[0].declarations[0];
      assert.deepEqual(directTarget.target, { ...declaration, kind: kinds[declaration.kind] }, source);
      const { name } = directTarget.target;
      assert.equal(raw.subarray(name.start, name.end).toString(), name.text);
    }
  }
  return candidate;
}

test("unique direct class, interface, alias and enum targets include forward declarations and self references", () => {
  const source = "type Ref = Later | I | A | E; class Later {} interface I {} type A = string; enum E { Value }";
  for (const filename of ["direct.ts", "direct.tsx", "direct.mts", "direct.cts", "direct.d.ts"]) {
    check(source, ["class:Later", "interface:I", "type_alias:A", "enum:E"], filename);
  }
  check("type Recursive = Recursive | I; interface I {}", ["type_alias:Recursive", "interface:I"]);
  check("type A<T> = T | I; interface I {}", ["alias_parameter", "interface:I"]);
});

test("export wrappers and declaration modifiers preserve complete target identity", () => {
  check("type Ref = C | I | A | E | D; export abstract class C {} export interface I {} export type A = string; export const enum E { X } export default class D {}",
    ["class:C", "interface:I", "type_alias:A", "enum:E", "class:D"]);
  check("declare abstract class C {} type Ref = C; export { C };", ["class:C"]);
  check("@decorator export class C {} type Ref = C;", ["class:C"]);
  check("export default class {} interface I {} type Ref = I;", ["interface:I"]);
});

test("duplicate, merged, imported and value bindings cannot be mistaken for one direct type", () => {
  for (const declarations of [
    "interface X {} interface X {}", "class X {} namespace X {}", "type X = string; type X = number;",
    "interface X {} const X = 1;", "interface X {} function X() {}", "interface X {} const { value: X } = object;",
  ]) check(`${declarations} type Ref = X;`, ["multiple_source_bindings"]);
  for (const imported of ['import X from "absent";', 'import { Original as X } from "absent";', 'import * as X from "absent";', 'import X = require("absent");']) {
    check(`${imported} interface X {} type Ref = X;`, ["multiple_source_bindings"]);
    check(`${imported} type Ref = X;`, ["source_import"]);
  }
  check("const [X, ...Rest] = array; const {Y = 1, ...Others} = object; type Ref = X | Rest | Y | Others | Missing;",
    Array(5).fill("no_direct_type_declaration"));
});

test("local aliases, qualified names and type-local scopes stay explicit exclusions", () => {
  check("interface I {} namespace N { type A = I; } function f() { type A = I; } type A = N.I | I;",
    ["non_direct_alias", "non_direct_alias", "qualified_reference", "interface:I"]);
  check("interface I {} type A = { field: I };", ["interface:I"]);
  check("interface I {} type A = I extends infer T ? I : I;", Array(3).fill("type_local_scope"));
  check("interface I {} type A = { [K in keyof I]: I };", Array(2).fill("type_local_scope"));
  check("interface I {} type A = <I>() => I;", ["type_local_scope"]);
  check("interface I {} type A = { f<I>(): I; new(): I; (): I; [key: string]: I };", Array(4).fill("type_local_scope"));
  check("interface I {} type A = { get value(): I; set value(arg: I); };", Array(2).fill("type_local_scope"));
  check("interface I {} type A = { [(() => { interface Local { get value(): I; } return value; })()]: I };", ["type_local_scope", "interface:I"]);
  check("interface I {} type A = { [(class { get value(): I { return value; } }).name]: I };", ["expression_scope", "interface:I"]);
  check("interface I {} type A = { [((): I => value)()]: I };", ["expression_scope", "interface:I"]);
  check('interface I {} type A = import("absent").Member<I> | typeof value<I>;', ["interface:I", "interface:I"]);
});

test("non-flat source bindings, global augmentation and namespace exports are not guessed", () => {
  for (const statement of ["if (condition) { var I; }", "{ let I; }", "for (var I of values) {}", "try {} catch (I) {}", "label: { function I() {} }"] ) {
    const result = check(`interface I {} ${statement} type Ref = I;`, ["source_scope_unqualified"]);
    assert.deepEqual(result.scopeProblems, ["nonflat_source_statements"]);
  }
  const global = check("export {}; interface I {} declare global { interface I {} } type Ref = I;", ["source_scope_unqualified"]);
  assert.deepEqual(global.scopeProblems, ["global_augmentation"]);
  check("export as namespace Library; interface I {} type Ref = I;", ["source_scope_unqualified"]);
});

test("normal and escaped names use original UTF-8 anchors and syntax refusal keeps no links", () => {
  const source = String.raw`// 🦀
type Ref = C | __proto__ | constructor;
export interface \u0043 {}
interface __proto__ {}
interface constructor {}
`.replace(/\n/gu, "\r\n");
  const report = check(source, [String.raw`interface:\u0043`, "interface:__proto__", "interface:constructor"]);
  assert.equal(report.references[0].directTarget.target.name.start, Buffer.from(source).indexOf(String.raw`\u0043`));
  check("\uFEFFinterface I {} type Ref = I;", ["interface:I"]);
  for (const raw of [Buffer.from("interface I {} type Ref = I; type Broken = ;"), Buffer.from([0xff])]) {
    for (const project of [projectOxcDirectTypeTargets.bind(null, oxc), projectTypeScriptDirectTypeTargets.bind(null, ts)]) {
      assert.equal(project("invalid.ts", raw).status, "native_rejected");
    }
  }
});

test("the complete corpus keeps excluded rows and refuses wrong targets, missing links or changed inventory", (t) => {
  const work = mkdtempSync(join(tmpdir(), "fdu-direct-types-"));
  t.after(() => rmSync(work, { recursive: true, force: true }));
  const hash = (bytes) => createHash("sha256").update(bytes).digest("hex");
  const files = [["a.ts", "class Target {} type Ref = Target | Missing;"], ["zero.ts", "type Zero = string;"]].map(([source, text]) => {
    const raw = Buffer.from(text);
    writeFileAtomicSync(join(work, source), raw);
    return { source, bytes: raw.length, sha256: hash(raw), ...projectAliasBindings(ts, source, raw) };
  });
  const pin = hash(files.map(({ source, sha256 }) => `${JSON.stringify(source)}\t${sha256}\n`).join(""));
  const oracle = { schema: 1, projection: "typescript-alias-compiler-bindings", sourceManifestSha256: pin,
    oracle: { typescript: ts.version, node: process.version }, expectation: "positive_references",
    summary: { files: 2, observedFiles: 2, references: 2 }, files };
  const result = compareDirectTypeTargetCorpus(ts, oxc, work, pin, oracle);
  assert.deepEqual(result.summary, { files: 2, exactFiles: 2, references: 2, linked: 1, excluded: 1,
    disagreements: 0, byTargetKind: { class: 1 }, exclusions: { no_direct_type_declaration: 1 } });
  assert.deepEqual(result.files[0].references.map(({ compilerBindings }) => compilerBindings), files[0].references.map(({ bindings }) => bindings));
  for (const change of [
    (copy) => copy.files.pop(), (copy) => { copy.files[0].references[0].owner++; },
    (copy) => { copy.files[0].references[0].bindings[0].start++; },
    (copy) => { copy.summary.references--; }, (copy) => { copy.expectation = "zero_references"; },
  ]) {
    const copy = structuredClone(oracle); change(copy);
    assert.throws(() => compareDirectTypeTargetCorpus(ts, oxc, work, pin, copy), assert.AssertionError);
  }
  const wrong = structuredClone(oracle);
  wrong.files[0].references[0].bindings[0].declarations[0].name.start++;
  assert.equal(compareDirectTypeTargetCorpus(ts, oxc, work, pin, wrong).summary.disagreements, 1);
  const missing = { parseSync: (...args) => {
    const parsed = oxc.parseSync(...args);
    if (parsed.program.body[0].type === "ClassDeclaration") parsed.program.body[0].id.name = "Different";
    return parsed;
  } };
  const bad = compareDirectTypeTargetCorpus(ts, missing, work, pin, oracle);
  assert.ok(bad.summary.disagreements > 0);
  assert.equal(bad.summary.references, 2);
  assert.equal(bad.files[0].references[0].directTarget.outcome, "excluded");
  writeFileAtomicSync(join(work, "a.ts"), "class Changed {} type Ref = Changed;");
  assert.throws(() => compareDirectTypeTargetCorpus(ts, oxc, work, pin, oracle), /original bytes differ/u);
});
