// TYPESCRIPT_DIR=... node --test explorations/code-structure/test_compare_typescript_relative_targets.mjs
import assert from "node:assert/strict";
import test from "node:test";
import { loadTypeScript, projectImports } from "./collect_typescript_declaration_oracle.mjs";
import { resolveCompilerTarget, resolveInventoryTarget, sourceInventory } from "./compare_typescript_relative_targets.mjs";

const ts = loadTypeScript(process.env.TYPESCRIPT_DIR);
const source = "src/entry.ts";
const inventory = sourceInventory([
  source, "index.ts", "src/index.ts",
  "src/api.ts", "src/api.tsx", "src/api.d.ts", "src/api.js", "src/api/index.ts",
  "src/direct.js", "src/direct/index.ts", "src/append.js.ts", "src/component.tsx", "src/component.ts",
  "src/contracts.d.ts", "src/mode.mts", "src/mode.mjs", "src/only-types.d.mts",
  "src/request.cts", "src/request.cjs", "src/only-common.d.cts", "src/runtime.cjs", "src/runtime.mjs",
  "src/point.ts", "src/point/index.ts", "src/folder.ts/index.ts", "src/fake.ts/ignored.ts",
  "src/word.test.ts", "src/styles.d.css.ts", "src/config.d.json.ts", "src/Case.ts",
]);

test("Bundler substitutions and indexes match the individually labelled whole paths", () => {
  const cases = [
    ["./api.js", "src/api.ts"],
    ["./api", "src/api.ts"],
    ["./api/", "src/api/index.ts"],
    ["./direct", "src/direct.js"],
    ["./direct/", "src/direct/index.ts"],
    ["./append.js", "src/append.js.ts"],
    ["./component.jsx", "src/component.tsx"],
    ["./component.js", "src/component.ts"],
    ["./contracts.js", "src/contracts.d.ts"],
    ["./contracts.d.ts", "src/contracts.d.ts"],
    ["./mode.mjs", "src/mode.mts"],
    ["./mode", null],
    ["./only-types.mjs", "src/only-types.d.mts"],
    ["./request.cjs", "src/request.cts"],
    ["./request", null],
    ["./only-common.cjs", "src/only-common.d.cts"],
    ["./runtime.cjs", "src/runtime.cjs"],
    ["./runtime.mjs", "src/runtime.mjs"],
    ["./point/.", "src/point/index.ts"],
    ["./point/extra/..", "src/point/index.ts"],
    ["./folder.ts", "src/folder.ts/index.ts"],
    ["./fake", null],
    ["./word.test", "src/word.test.ts"],
    ["./styles.css", "src/styles.d.css.ts"],
    ["./config.json", "src/config.d.json.ts"],
    ["./missing.js", null],
    ["./case", null],
    [".", "src/index.ts"],
    ["..", "index.ts"],
  ];
  for (const [specifier, target] of cases) {
    assert.equal(resolveInventoryTarget(inventory, source, specifier).target, target, specifier);
    assert.deepEqual(resolveCompilerTarget(ts, inventory, source, specifier), { target }, specifier);
  }
});

test("precedence chooses a target while retaining the other file and directory candidates", () => {
  assert.deepEqual(resolveInventoryTarget(inventory, source, "./api.js"), {
    target: "src/api.ts", via: "extension_substitution", shadowed: ["src/api.tsx", "src/api.d.ts", "src/api.js"],
  });
  assert.deepEqual(resolveInventoryTarget(inventory, source, "./direct"), {
    target: "src/direct.js", via: "implicit_extension", shadowed: ["src/direct/index.ts"],
  });
  assert.deepEqual(resolveInventoryTarget(inventory, source, "./append.js"), {
    target: "src/append.js.ts", via: "implicit_extension", shadowed: [],
  });
  assert.throws(() => sourceInventory(["a.ts", "a.ts"]), /Duplicate inventory file/u);
  assert.throws(() => sourceInventory(["a.ts", "a.ts/index.ts"]), /file and directory/u);
  assert.throws(() => sourceInventory(["src/package.json"]), /outside the supported source suffixes/u);
});

test("literal written imports and re-exports resolve without loading packages or querying outside the inventory", () => {
  const raw = Buffer.from(`import type { T } from './contracts.js';
export { value } from './api.js';
const loaded = import('./mode.mjs');
const computed = import(name);
import other from 'package-name';
`);
  const written = projectImports(ts, source, raw);
  assert.equal(written.status, "accepted");
  assert.deepEqual(written.imports.map(({ kind, statementTypeOnly, specifier }) => [kind, statementTypeOnly, specifier]), [
    ["static_import", true, "./contracts.js"],
    ["export_from", false, "./api.js"],
    ["dynamic_import", false, "./mode.mjs"],
    ["static_import", false, "package-name"],
  ]);
  for (const [specifier, excluded] of [
    ["package-name", "nonrelative"],
    ["#alias", "nonrelative"],
    ["./api.js?raw", "nonstandard_spelling"],
    [String.raw`.\api.js`, "nonstandard_spelling"],
    ["../../source-inventory/src/api.js", "outside_inventory"],
  ]) {
    assert.deepEqual(resolveInventoryTarget(inventory, source, specifier), { excluded });
    assert.deepEqual(resolveCompilerTarget(ts, inventory, source, specifier), { excluded });
  }
});
