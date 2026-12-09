import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import test from "node:test";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { projectAliasBindings } from "./collect_typescript_alias_binding_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import { compareImportedTypeTargets } from "./compare_typescript_imported_type_targets.mjs";

const ts = loadTypeScript(process.env.TYPESCRIPT_DIR);
const oxc = await loadOxc(process.env.OXC_DIR);
const hash = (value) => createHash("sha256").update(value).digest("hex");

function fixture(inputs) {
  const sources = new Map(Object.keys(inputs).sort().map((path) => [path, Buffer.from(inputs[path])]));
  const files = [...sources].map(([source, raw]) => ({ source, bytes: raw.length, sha256: hash(raw), ...projectAliasBindings(ts, source, raw) }));
  const references = files.reduce((count, file) => count + file.references.length, 0);
  return { sources, oracle: {
    schema: 1, projection: "typescript-alias-compiler-bindings", oracle: { typescript: ts.version, node: process.version },
    sourceManifestSha256: hash(files.map(({ source, sha256 }) => `${JSON.stringify(source)}\t${sha256}\n`).join("")),
    expectation: references ? "positive_references" : "zero_references",
    summary: { files: files.length, observedFiles: files.length, references }, files,
  } };
}

function check(inputs, labels) {
  const { sources, oracle } = fixture(inputs);
  const report = compareImportedTypeTargets(ts, oxc, sources, oracle);
  assert.equal(report.summary.disagreements, 0, JSON.stringify(report));
  assert.equal(report.summary.references, oracle.summary.references);
  const uses = report.files.find(({ source }) => source === "use.ts").references;
  assert.deepEqual(uses.map(({ importedTarget: target }) => target.outcome === "linked"
    ? `${target.target.kind}:${target.target.source}:${target.target.name.text}` : target.reason), labels);
  return report;
}

test("named imports link to actual directly exported type declarations and exact original anchors", () => {
  const inputs = {
    "defs.ts": "export class C {} export interface I {} export type A = string; export enum E { X }",
    "use.ts": 'import type { C as Renamed, I, A, E } from "./defs.js"; type Ref = Renamed | I | A | E;',
    "zero.ts": "type Zero = string;",
  };
  const report = check(inputs, ["class:defs.ts:C", "interface:defs.ts:I", "type_alias:defs.ts:A", "enum:defs.ts:E"]);
  assert.equal(report.summary.linked, 4);
  const target = report.files.find(({ source }) => source === "use.ts").references[0].importedTarget;
  assert.equal(target.binding.name.text, "Renamed");
  assert.equal(target.binding.import.imported.text, "C");
  assert.equal(target.binding.import.typeOnly, true);
  assert.equal(target.binding.import.module.text, '"./defs.js"');
  assert.equal(Buffer.from(inputs["defs.ts"]).subarray(target.target.start, target.target.end).toString(), "export class C {}");
  assert.deepEqual(report.files.find(({ source }) => source === "zero.ts").references, []);
});

test("item type-only flags, renamed and string-named imports preserve written identity", () => {
  const report = check({
    "defs.ts": "// 🦀\r\nexport interface \\u0049 {}\r\nexport class C {}",
    "use.ts": '\uFEFFimport { type I as Renamed, "C" as Other } from "./defs.js"; type Ref = Renamed | Other;',
  }, ["interface:defs.ts:\\u0049", "class:defs.ts:C"]);
  const uses = report.files.find(({ source }) => source === "use.ts").references;
  assert.equal(uses[0].importedTarget.binding.import.typeOnly, true);
  assert.equal(uses[1].importedTarget.binding.import.typeOnly, false);
  assert.equal(uses[1].importedTarget.binding.import.imported.text, '"C"');
  check({ "defs.ts": "@decorator export class C {}", "use.ts": 'import { C } from "./defs"; type Ref = C;' }, ["class:defs.ts:C"]);
});

test("the pinned relative profile handles extension substitution, index files, missing and excluded requests", () => {
  check({ "defs/index.ts": "export interface I {}", "use.ts": 'import {I} from "./defs"; type Ref = I;' }, ["interface:defs/index.ts:I"]);
  check({ "defs.mts": "export interface I {}", "use.ts": 'import {I} from "./defs.mjs"; type Ref = I;' }, ["interface:defs.mts:I"]);
  check({ "defs.ts": "export class I {}", "defs.tsx": "export interface I {}", "use.ts": 'import {I} from "./defs.js"; type Ref = I;' }, ["class:defs.ts:I"]);
  check({ "defs.ts": "export class I {}", "defs.tsx": "export interface I {}", "use.ts": 'import {I} from "./defs.jsx"; type Ref = I;' }, ["interface:defs.tsx:I"]);
  for (const [specifier, reason] of [["package", "nonrelative"], ["../defs", "outside_inventory"], ["./absent", "missing_module"], ["./defs?query", "nonstandard_spelling"]]) {
    check({ "defs.ts": "export interface I {}", "use.ts": `import {I} from "${specifier}"; type Ref = I;` }, [reason]);
  }
});

test("source scope and import-form boundaries cannot become imported declaration links", () => {
  const defs = { "defs.ts": "export interface I {} export default class Default {}" };
  check({ ...defs, "use.ts": 'import {I} from "./defs"; type Ref<I> = I; type Other = I;' }, ["alias_parameter", "interface:defs.ts:I"]);
  check({ ...defs, "use.ts": 'import {I} from "./defs"; type Ref = I extends infer T ? I : I;' }, Array(3).fill("type_local_scope"));
  check({ ...defs, "use.ts": 'import {I} from "./defs"; namespace N { type Ref = I; }' }, ["non_direct_alias"]);
  check({ ...defs, "use.ts": 'import * as N from "./defs"; type Ref = N.I;' }, ["qualified_reference"]);
  check({ ...defs, "use.ts": 'import type * as N from "./defs"; type Ref = N;' }, ["non_named_import"]);
  check({ ...defs, "use.ts": 'import I from "./defs"; type Ref = I;' }, ["non_named_import"]);
  check({ ...defs, "use.ts": 'import I = require("./defs"); type Ref = I;' }, ["non_named_import"]);
  check({ ...defs, "use.ts": 'import {default as I} from "./defs"; type Ref = I;' }, ["default_export"]);
  for (const declaration of ["interface I {}", "namespace I {}", 'import {I} from "./defs";']) {
    check({ ...defs, "use.ts": `import {I} from "./defs"; ${declaration} type Ref = I;` }, ["multiple_source_bindings"]);
  }
});

test("target export forms and merged or augmented declarations remain explicit exclusions", () => {
  const use = { "use.ts": 'import {I} from "./defs"; type Ref = I;' };
  for (const [source, reason] of [
    ["interface I {}", "no_direct_type_export"],
    ["interface I {} export {I};", "indirect_export"],
    ['export {I} from "./other";', "indirect_export"],
    ['export * from "./other";', "no_direct_type_export"],
    ["export interface I {} export interface I {}", "multiple_target_exports"],
    ["export interface I {} interface I {}", "multiple_target_bindings"],
    ["export interface I {} const I = 1;", "multiple_target_bindings"],
    ["export interface I {} export {I};", "multiple_target_exports"],
    ["export interface I {} export = I;", "export_assignment"],
    ["export interface I {} if (condition) { var other; }", "target_scope_unqualified"],
  ]) check({ ...use, "defs.ts": source, "other.ts": "export interface I {}" }, [reason]);
  check({ ...use, "defs.ts": "export interface I {}", "augment.ts": 'export {}; declare module "./defs" { interface I {extra: string} }' }, ["target_augmented"]);
  check({ ...use, "defs.ts": 'export interface I {} export * from "./other";', "other.ts": "export interface I {}" }, ["interface:defs.ts:I"]);
  check({ ...use, "defs.ts": "export interface I {}", "other.ts": "export interface I {}",
    "augment.ts": 'export {}; declare module "./other" { interface I {extra: string} }' }, ["interface:defs.ts:I"]);
  check({ ...use, "defs.ts": "export interface I {}", "augment.ts": "export {}; declare global { interface I {extra: string} }" }, ["interface:defs.ts:I"]);
  check({ ...use, "defs.ts": "export interface I {}", "ambient.ts": 'declare module "*" { export interface I {} }' }, ["interface:defs.ts:I"]);
});

test("declaration identities do not expand recursive types or require a runtime import order", () => {
  const cyclic = check({
    "defs.ts": 'import type {Ref} from "./use"; export type I = Ref;',
    "use.ts": 'import type {I} from "./defs"; export type Ref = I;',
  }, ["type_alias:defs.ts:I"]);
  assert.equal(cyclic.summary.linked, 2);
  check({ "use.ts": 'import type {I as Imported} from "./use"; export interface I {} type Ref = Imported;' }, ["interface:use.ts:I"]);
  const generic = check({
    "defs.ts": "export interface I<T> { value: T }",
    "use.ts": 'import {I} from "./defs"; type Local = string; type Ref = I<Local>;',
  }, ["interface:defs.ts:I", "same_file_declaration"]);
  assert.equal(generic.summary.references, 2);
});

test("the complete denominator catches missing links, wrong checker targets and corrupted source receipts", () => {
  const { sources, oracle } = fixture({
    "defs.ts": "export interface I {} export interface Other {}",
    "use.ts": 'import {I} from "./defs"; type Ref = I;', "zero.ts": "type Zero = string;",
  });
  const result = compareImportedTypeTargets(ts, oxc, sources, oracle);
  assert.equal(result.summary.linked, 1);
  const missing = { parseSync: (...args) => {
    const parsed = oxc.parseSync(...args);
    if (args[0] === "defs.ts") parsed.program.body[0].declaration.id.name = "Different";
    return parsed;
  } };
  const omitted = compareImportedTypeTargets(ts, missing, sources, oracle);
  assert.ok(omitted.summary.disagreements > 0);
  assert.equal(omitted.summary.references, 1);
  const wrongCompiler = { ...ts, createProgram: (...args) => {
    const program = ts.createProgram(...args), checker = program.getTypeChecker();
    const other = program.getSourceFile("/source-inventory/defs.ts").statements[1];
    return { ...program, getTypeChecker: () => ({ ...checker, getAliasedSymbol: () => ({ getDeclarations: () => [other] }) }) };
  } };
  assert.equal(compareImportedTypeTargets(wrongCompiler, oxc, sources, oracle).summary.disagreements, 1);
  for (const change of [
    (copy) => { copy.files.pop(); }, (copy) => { copy.files[1].references[0].owner++; },
    (copy) => { copy.summary.references--; }, (copy) => { copy.expectation = "zero_references"; },
  ]) {
    const copy = structuredClone(oracle); change(copy);
    assert.throws(() => compareImportedTypeTargets(ts, oxc, sources, copy), assert.AssertionError);
  }
  const wrongImport = structuredClone(oracle);
  wrongImport.files[1].references[0].bindings[0].declarations[0].name.start++;
  assert.equal(compareImportedTypeTargets(ts, oxc, sources, wrongImport).summary.disagreements, 1);
  const changed = new Map(sources); changed.set("defs.ts", Buffer.from("export interface Wrong {}"));
  assert.throws(() => compareImportedTypeTargets(ts, oxc, changed, oracle), assert.AssertionError);
  const absent = new Map(sources); absent.delete("zero.ts");
  assert.throws(() => compareImportedTypeTargets(ts, oxc, absent, oracle), /inventory differs/u);
  const zero = fixture({ "zero.ts": "type Zero = string;" });
  const empty = compareImportedTypeTargets(ts, oxc, zero.sources, zero.oracle);
  assert.equal(empty.expectation, "zero_references");
  assert.equal(empty.summary.exactFiles, 1);
  assert.equal(empty.summary.references, 0);
});
