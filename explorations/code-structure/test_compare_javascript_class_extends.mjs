import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { compareClassExtendsSource } from "./compare_javascript_class_extends.mjs";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";

const typescript = process.env.TYPESCRIPT_DIR;
const oxcDirectory = process.env.OXC_DIR;
const ts = loadTypeScript(typescript);
const oxc = await loadOxc(oxcDirectory);

function project(source, mode = "commonjs") {
  const result = compareClassExtendsSource(ts, oxc, mode === "jsx" ? "sample.jsx" : "sample.cjs", mode, Buffer.from(source));
  assert.equal(result.status, "exact", JSON.stringify(result));
  return result.references;
}

function locate(source, text, group = text) {
  const original = Buffer.from(source);
  const parent = original.indexOf(group);
  assert.ok(parent >= 0, group);
  const start = original.indexOf(text, parent);
  const end = start + Buffer.byteLength(text);
  assert.ok(start >= parent && end <= parent + Buffer.byteLength(group), text);
  return [start, end];
}

test("authored class and parenthesized reference anchors retain BOM, CRLF and UTF-8 coordinates", () => {
  const source = "\uFEFF// 🦊\r\nclass 原 {}\r\nclass 藤 extends ( /* 中 */ \\u539f ) { /* body */ }\r\n";
  const parent = { name: "原", span: locate(source, "原", "class 原") };
  assert.deepEqual(project(source), [{
    owner: {
      scope: "direct_declaration", name: { name: "藤", span: locate(source, "藤", "class 藤") },
      bodyStart: locate(source, "{", "{ /* body */ }")[0],
    },
    reference: { shape: "identifier", span: locate(source, "( /* 中 */ \\u539f )"),
      identifier: { name: "原", span: locate(source, "\\u539f") } },
    target: { status: "same_file_class", declaration: parent, order: "earlier" },
  }]);
});

test("links identify direct class declarations before, after and at the owner", () => {
  const source = `#!/usr/bin/env node
class Earlier {}
class Before extends Later {}
class Later extends Earlier {}
class Self extends Self {}
Earlier = replacement;
class AfterWrite extends Earlier {}
`;
  const result = project(source);
  assert.deepEqual(result.map(({ owner, target }) => [owner.name.name, target]), [
    ["Before", { status: "same_file_class", declaration: { name: "Later", span: locate(source, "Later", "class Later") }, order: "later" }],
    ["Later", { status: "same_file_class", declaration: { name: "Earlier", span: locate(source, "Earlier", "class Earlier") }, order: "earlier" }],
    ["Self", { status: "same_file_class", declaration: { name: "Self", span: locate(source, "Self", "class Self extends") }, order: "self" }],
    ["AfterWrite", { status: "same_file_class", declaration: { name: "Earlier", span: locate(source, "Earlier", "class Earlier") }, order: "earlier" }],
  ]);
});

test("nested/conditional owners, class expressions and runtime targets remain written occurrences", () => {
  const source = `class Base {}
if (flag) { class Base {} class InBlock extends Base {} }
function wrap(Base) { class Shadowed extends Base {} }
const BoundExpression = class Inside extends Base {};
const anonymous = class extends Base {};
class UsesExpression extends BoundExpression {}
class Computed extends (api['Base']) {}
class Factory extends make(Base) {}
class NoParent extends (null) {}
class UsesDirect extends Base {}
class UsesNested extends InBlock {}
{ class FromOuter extends Base {} }
switch (flag) { case 0: class InCase extends Base {} }
class Container { static { class StaticParent {} class StaticChild extends StaticParent {} } }
`;
  const result = project(source);
  assert.deepEqual(result.map(({ owner, reference, target }) => [owner.name?.name ?? null, owner.scope, reference.shape, target.status]), [
    ["InBlock", "nested_declaration", "identifier", "same_file_class"],
    ["Shadowed", "nested_declaration", "identifier", "no_class_in_same_scope"],
    ["Inside", "expression", "identifier", "outside_class_statement_list"],
    [null, "expression", "identifier", "outside_class_statement_list"],
    ["UsesExpression", "direct_declaration", "identifier", "no_class_in_same_scope"],
    ["Computed", "direct_declaration", "expression", "expression"],
    ["Factory", "direct_declaration", "expression", "expression"],
    ["NoParent", "direct_declaration", "null_literal", "null_literal"],
    ["UsesDirect", "direct_declaration", "identifier", "same_file_class"],
    ["UsesNested", "direct_declaration", "identifier", "no_class_in_same_scope"],
    ["FromOuter", "nested_declaration", "identifier", "no_class_in_same_scope"],
    ["InCase", "nested_declaration", "identifier", "outside_class_statement_list"],
    ["StaticChild", "nested_declaration", "identifier", "same_file_class"],
  ]);
  assert.deepEqual(result[0].target.declaration, { name: "Base", span: locate(source, "Base", "Base {} class InBlock") });
  assert.deepEqual(result[12].target.declaration, { name: "StaticParent", span: locate(source, "StaticParent", "class StaticParent") });
  assert.deepEqual(result[5].reference.span, locate(source, "(api['Base'])"));
  assert.deepEqual(result[6].reference.span, locate(source, "make(Base)"));
});

test("JSX module grammar keeps exported declarations and class expressions distinct", () => {
  const source = `import External from "./elsewhere.jsx";
export class Parent extends External { render() { return <aside/>; } }
const tree = <div>{class Inline extends Parent {}}</div>;
export default class extends Parent {}
`;
  const references = project(source, "jsx");
  assert.deepEqual(references.map(({ owner, target }) => [owner.name?.name ?? null, owner.scope, target.status]), [
    ["Parent", "direct_declaration", "no_class_in_same_scope"],
    ["Inline", "expression", "outside_class_statement_list"],
    [null, "direct_declaration", "same_file_class"],
  ]);
  assert.deepEqual(references[2].target.declaration, { name: "Parent", span: locate(source, "Parent", "class Parent") });
});

test("whole-file syntax refusal never promotes a valid prefix", () => {
  for (const suffix of ["class Child extends {}", "class Base {}", "class A extends super.Receiver {}"]) {
    const raw = Buffer.from(`class Base {} class C extends Base {}\n${suffix}`);
    const result = compareClassExtendsSource(ts, oxc, "bad.cjs", "commonjs", raw);
    assert.equal(result.status, "source_refused", suffix);
    assert.equal(result.references, undefined);
  }
  const jsx = compareClassExtendsSource(ts, oxc, "bad.jsx", "jsx",
    Buffer.from("class Base {} class C extends Base {}\nconst broken = <div>;"));
  assert.equal(jsx.status, "disagreement");
  assert.equal(jsx.references, undefined);
  assert.equal(compareClassExtendsSource(ts, oxc, "bad.cjs", "commonjs", Buffer.from([0xff])).status, "source_refused");
  assert.equal(compareClassExtendsSource(ts, oxc, "bad.tsx", "jsx", Buffer.from("class C extends Base {}")).status, "source_refused");
});

test("CLI pins every file, including zero-reference files, and fails a missing denominator", (t) => {
  const work = mkdtempSync(join(tmpdir(), "fdu-javascript-heritage-"));
  t.after(() => rmSync(work, { recursive: true }));
  const root = join(work, "sources");
  mkdirSync(root);
  const files = [["with.cjs", "class A {} class B extends A {}"], ["zero.cjs", "class A {}"]];
  const hash = (value) => createHash("sha256").update(value).digest("hex");
  for (const [path, text] of files) writeFileAtomicSync(join(root, path), text);
  const pin = hash(files.map(([path, text]) => `${JSON.stringify(path)}\t${hash(text)}\n`).join(""));
  const output = join(work, "receipt.json");
  const script = fileURLToPath(new URL("compare_javascript_class_extends.mjs", import.meta.url));
  const run = (pin) => {
    const result = spawnSync(process.execPath, [script, typescript, oxcDirectory, "commonjs", root, pin, output],
      { encoding: "utf8", timeout: 90_000 });
    if (result.error) throw result.error;
    return result;
  };
  const complete = run(pin);
  assert.equal(complete.status, 0, complete.stderr);
  const receipt = JSON.parse(readFileSync(output));
  assert.deepEqual(receipt.summary, {
    files: 2, exactFiles: 2, filesWithReferences: 1, references: 1, linked: 1,
    scopes: { direct_declaration: 1 }, shapes: { identifier: 1 }, outcomes: { same_file_class: 1 }, targetOrder: { earlier: 1 }, failures: {},
  });
  assert.deepEqual(receipt.files[1].references, []);
  rmSync(output);
  rmSync(join(root, "zero.cjs"));
  const incomplete = run(pin);
  assert.equal(incomplete.status, 1);
  assert.match(incomplete.stderr, /source inventory differs/u);
  assert.throws(() => readFileSync(output), { code: "ENOENT" });
});
