import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import { projectOxcAliasReferences, projectTypeScriptAliasReferences } from "./compare_typescript_alias_references.mjs";
import { collectAliasBindingCorpus, projectAliasBindings } from "./collect_typescript_alias_binding_oracle.mjs";

const ts = loadTypeScript(process.env.TYPESCRIPT_DIR);
assert.equal(process.version, "v24.18.0");

test("compiler bindings preserve lexical declaration identities and every qualified segment", () => {
  const cases = [
    {
      source: "interface Target {}\ntype Ref = Target;",
      expected: [["Target", [["in_file_declaration", "InterfaceDeclaration", "Target"]]]],
    },
    {
      source: "type Ref = Later; interface Later {}",
      expected: [["Later", [["in_file_declaration", "InterfaceDeclaration", "Later"]]]],
    },
    {
      source: "type Ref<T> = T | Missing<T>;",
      expected: [
        ["T", [["alias_type_parameter", "TypeParameter", "T"]]],
        ["Missing", [["unavailable", "no_authored_symbol"]]],
        ["T", [["alias_type_parameter", "TypeParameter", "T"]]],
      ],
    },
    {
      source: "interface Item {}\nfunction f<Item>() { type Local = Item; }\ntype Outer = Item;",
      expected: [
        ["Item", [["in_file_declaration", "TypeParameter", "Item"]]],
        ["Item", [["in_file_declaration", "InterfaceDeclaration", "Item"]]],
      ],
    },
    {
      source: "namespace N { export interface Item {} export namespace Deep { export type Item = number; } }\ntype Ref = N.Item | N.Deep.Item;",
      expected: [
        ["N.Item", [["in_file_declaration", "ModuleDeclaration", "N"], ["in_file_declaration", "InterfaceDeclaration", "Item"]]],
        ["N.Deep.Item", [["in_file_declaration", "ModuleDeclaration", "N"], ["in_file_declaration", "ModuleDeclaration", "Deep"], ["in_file_declaration", "TypeAliasDeclaration", "Item"]]],
      ],
    },
    {
      source: "class C {}\nenum E { A }\ntype Ref = C | E | E.A;",
      expected: [
        ["C", [["in_file_declaration", "ClassDeclaration", "C"]]],
        ["E", [["in_file_declaration", "EnumDeclaration", "E"]]],
        ["E.A", [["in_file_declaration", "EnumDeclaration", "E"], ["in_file_declaration", "EnumMember", "A"]]],
      ],
    },
    {
      source: "type Ref<T> = T extends infer U ? U : { [K in keyof T]: K };",
      expected: [
        ["T", [["alias_type_parameter", "TypeParameter", "T"]]],
        ["U", [["in_file_declaration", "TypeParameter", "U"]]],
        ["T", [["alias_type_parameter", "TypeParameter", "T"]]],
        ["K", [["in_file_declaration", "TypeParameter", "K"]]],
      ],
    },
    {
      source: "const ValueOnly = 1; type Ref = ValueOnly;",
      expected: [["ValueOnly", [["unavailable", "no_authored_symbol"]]]],
    },
  ];
  for (const { source, expected } of cases) {
    const raw = Buffer.from(source);
    const report = projectAliasBindings(ts, "bindings.ts", raw);
    assert.equal(report.status, "observed");
    const actual = report.references.map(({ name, bindings }) => [name.text, bindings.map((binding) =>
      binding.outcome === "unavailable" ? [binding.outcome, binding.reason]
        : [binding.outcome, binding.declarations[0].kind, binding.declarations[0].name.text])]);
    assert.deepEqual(actual, expected, source);
    for (const reference of report.references) {
      assert.deepEqual(reference.bindings.map(({ start, end, text }) => ({ start, end, text })), reference.name.parts);
      for (const binding of reference.bindings) {
        for (const declaration of binding.declarations ?? []) {
          assert.equal(raw.subarray(declaration.name.start, declaration.name.end).toString(), declaration.name.text);
          assert.ok(declaration.start <= declaration.name.start && declaration.end >= declaration.name.end);
        }
      }
    }
  }
});

test("source imports retain their local binding and cannot stand in for a qualified member", () => {
  const source = `import Default, { Original as Named } from "absent";
import * as NS from "absent";
import Equals = require("absent");
namespace Local { export interface Item {} }
import LocalAlias = Local;
namespace Outer { export import Inner = NS; }
type Ref = Default | Named | NS.Member | Equals.Member | LocalAlias.Item | Outer.Inner.Member;
throw new Error("Source must never execute");
`;
  const report = projectAliasBindings(ts, "imports.ts", Buffer.from(source));
  assert.equal(report.status, "observed");
  assert.deepEqual(report.references.map(({ name, bindings }) => [name.text, bindings.map(({ outcome, reason }) => reason ?? outcome)]), [
    ["Default", ["source_import_binding"]],
    ["Named", ["source_import_binding"]],
    ["NS.Member", ["source_import_binding", "qualified_import_target_out_of_scope"]],
    ["Equals.Member", ["source_import_binding", "qualified_import_target_out_of_scope"]],
    ["LocalAlias.Item", ["source_import_binding", "qualified_import_target_out_of_scope"]],
    ["Outer.Inner.Member", ["in_file_declaration", "source_import_binding", "qualified_import_target_out_of_scope"]],
  ]);
  assert.deepEqual(report.references.slice(0, 5).map(({ bindings }) => bindings[0].declarations[0].import.kind),
    ["default", "named", "namespace", "equals", "equals"]);
  assert.equal(report.references[1].bindings[0].declarations[0].import.imported.text, "Original");
  assert.equal(report.references[4].bindings[0].declarations[0].import.module.kind, "entity_name");
  const typeImports = `import type Default from "absent";
import { type Original as Named } from "absent";
import type * as NS from "absent";
import type Equals = require("absent");
type Ref = Default | Named | NS.Member | Equals.Member;`;
  for (const filename of ["types.mts", "types.cts", "types.d.ts", "types.d.mts"]) {
    const typed = projectAliasBindings(ts, filename, Buffer.from(typeImports));
    assert.equal(typed.status, "observed");
    assert.equal(typed.references.length, 4);
    assert.deepEqual(typed.references.map(({ bindings }) => bindings[0].declarations[0].import.typeOnly), [true, true, true, true]);
  }
});

test("symbol observations retain mixed type/value declarations and do not assert semantic validity", () => {
  const mixed = projectAliasBindings(ts, "merged.ts", Buffer.from("const Token = 1; interface Token {} type Ref = Token;"));
  assert.deepEqual(mixed.references[0].bindings[0].declarations.map(({ kind }) => kind),
    ["VariableDeclaration", "InterfaceDeclaration"]);
  // TypeScript reports a source symbol even though these duplicate type aliases
  // are semantically invalid. This pins an observation, not a valid graph edge.
  const source = "type Duplicate = number; type Duplicate = string; type Ref = Duplicate;";
  const invalid = projectAliasBindings(ts, "duplicate.ts", Buffer.from(source));
  assert.equal(invalid.status, "observed");
  assert.deepEqual(invalid.references[0].bindings[0].declarations.map(({ kind, name }) => [kind, name.start]),
    [["TypeAliasDeclaration", source.indexOf("Duplicate")]]);
});

test("mixed import and local namespace symbols keep later qualified segments out of scope", () => {
  // These declarations conflict semantically but pass syntax admission. A local
  // declaration returned by the checker must not erase the source import boundary.
  for (const imported of [
    'import * as N from "absent";',
    'import { N } from "absent";',
    'import N = require("absent");',
  ]) {
    const source = `${imported}
namespace N { export interface X {} export namespace Nested { export interface Y {} } }
type Ref = N.X | N.Nested.Y;`;
    const report = projectAliasBindings(ts, "mixed-import.ts", Buffer.from(source));
    assert.equal(report.status, "observed");
    assert.deepEqual(report.references.map(({ name, bindings }) => [
      name.text, bindings.map(({ outcome, reason }) => reason ?? outcome),
    ]), [
      ["N.X", ["mixed_source_bindings", "qualified_import_target_out_of_scope"]],
      ["N.Nested.Y", ["mixed_source_bindings", "qualified_import_target_out_of_scope", "qualified_import_target_out_of_scope"]],
    ], imported);
    for (const { bindings } of report.references) {
      assert.ok(bindings.every((binding) => !Object.hasOwn(binding, "containsImport")));
    }
  }
});

test("merged declarations, escaped names and alias type-parameter ownership retain original byte anchors", () => {
  const source = String.raw`// 🦀
interface \u0054arget { a: number }
interface Target { b: number }
type Ref<T> = \u0054arget | T;
`.replace(/\n/gu, "\r\n");
  const raw = Buffer.from(source);
  const report = projectAliasBindings(ts, "unicode.ts", raw);
  assert.equal(report.status, "observed");
  const [target, parameter] = report.references;
  assert.deepEqual(target.bindings[0].declarations.map(({ name }) => name), [
    { start: raw.indexOf(String.raw`\u0054arget`), end: raw.indexOf(String.raw`\u0054arget`) + Buffer.byteLength(String.raw`\u0054arget`), text: String.raw`\u0054arget` },
    { start: raw.indexOf("Target {"), end: raw.indexOf("Target {") + 6, text: "Target" },
  ]);
  assert.equal(parameter.bindings[0].outcome, "alias_type_parameter");
  assert.equal(parameter.bindings[0].declarations[0].aliasOwner, raw.indexOf("Ref<T>"));
  assert.equal(parameter.bindings[0].declarations[0].name.start, raw.indexOf("T>"));
});

test("the corpus retains zero files, isolates globals, and refuses changed qualification or bytes", async (t) => {
  const oxc = await loadOxc(process.env.OXC_DIR);
  const work = mkdtempSync(join(tmpdir(), "fdu-alias-bindings-"));
  t.after(() => rmSync(work, { recursive: true, force: true }));
  const hash = (raw) => createHash("sha256").update(raw).digest("hex");
  const files = [["a.ts", "interface Shared {}"], ["b.ts", "type Ref = Shared;"]].map(([source, text]) => {
    const raw = Buffer.from(text);
    writeFileAtomicSync(join(work, source), raw);
    const reference = projectTypeScriptAliasReferences(ts, source, raw);
    assert.deepEqual(projectOxcAliasReferences(oxc, source, raw), reference);
    const { aliases, references, excluded } = reference;
    return { source, bytes: raw.length, sha256: hash(raw), aliases, references, excluded };
  });
  const pin = hash(files.map(({ source, sha256 }) => `${JSON.stringify(source)}\t${sha256}\n`).join(""));
  const qualified = {
    schema: 1, sourceManifestSha256: pin, expectation: "positive_references",
    oracle: { name: "typescript", version: "5.9.3" },
    candidate: { name: "oxc-parser", version: "0.95.0" },
    summary: { files: 2, exactFiles: 2, disagreements: 0, aliases: 1, references: 1, qualified: 0 }, files,
  };
  const report = collectAliasBindingCorpus(ts, work, pin, qualified);
  assert.equal(report.summary.observedFiles, 2);
  assert.equal(report.summary.references, 1);
  assert.equal(report.files[0].references.length, 0);
  assert.equal(report.files[1].references[0].bindings[0].reason, "no_authored_symbol");
  for (const mutate of [
    (copy) => copy.files.pop(),
    (copy) => { copy.files[1].references[0].owner++; },
    (copy) => { copy.files[1].references[0].name.parts[0].start++; },
    (copy) => { copy.summary.references++; },
    (copy) => { copy.summary.disagreements = 1; },
    (copy) => { copy.expectation = "zero_references"; },
    (copy) => { copy.sourceManifestSha256 = "0".repeat(64); },
  ]) {
    const copy = structuredClone(qualified);
    mutate(copy);
    assert.throws(() => collectAliasBindingCorpus(ts, work, pin, copy), assert.AssertionError);
  }
  writeFileAtomicSync(join(work, "a.ts"), "interface Altered {}");
  assert.throws(() => collectAliasBindingCorpus(ts, work, pin, qualified), /qualified bytes differ/u);
});

test("syntax refusal discards all facts and a true-zero alias file stays observable", () => {
  for (const raw of [Buffer.from("type Before = Target; type Broken = ;"), Buffer.from([0xff])]) {
    const report = projectAliasBindings(ts, "bad.ts", raw);
    assert.equal(report.status, "native_rejected");
    assert.deepEqual(report.references, []);
  }
  assert.equal(projectAliasBindings(ts, "bad.js", Buffer.from("type Ref = Target;")).status, "native_rejected");
  assert.deepEqual(projectAliasBindings(ts, "zero.ts", Buffer.from("type Zero = string;")), {
    status: "observed", diagnostics: [], aliases: 1, references: [],
    excluded: { typeQuery: 0, importType: 0, typeofImportType: 0 },
  });
});
