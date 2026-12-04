// node --experimental-import-meta-resolve --test explorations/code-structure/test_compare_javascript_esm_relative_targets.mjs
import assert from "node:assert/strict";
import { renameSync, symlinkSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import test from "node:test";
import { pathToFileURL } from "node:url";
import { sourceInventory } from "./compare_typescript_relative_targets.mjs";
import {
  assertPinnedNode, javascriptFilesBelow, resolveEsmInventoryTarget, resolveNodeEsmTarget, withNodeInventory,
} from "./compare_javascript_esm_relative_targets.mjs";

assertPinnedNode();
const source = "src/entry.mjs";
const inventory = sourceInventory([
  source, "index.js", "src/exact.js", "src/exact.mjs", "src/only.mjs", "src/dir/index.js",
  "src/lookalike.js/index.js", "src/space name.js", "src/hash#name.js", "src/query?name.js",
  "src/percent%2F.js", "src/Café.js", "src/Case.js", "src/module.cjs", "src/view.jsx",
  "src/\ufffd.js", "src/\u{1f980}.js",
  "src/encoded%20folder/entry.mjs", "src/encoded%20folder/local.js",
]);
const resolved = (path) => ({ status: "resolved", path });
const missing = (path) => ({ status: "missing", path });
const directory = (path) => ({ status: "directory", path });
const excluded = (reason, path) => ({ status: "excluded", reason, ...(path ? { path } : {}) });
const invalid = { status: "invalid_file_path" };

test("exact files, percent-escaped names, directory refusals, and missing paths match Node ESM", () => {
  const cases = [
    ["./exact.js", resolved("src/exact.js")],
    ["./exact.mjs", resolved("src/exact.mjs")],
    ["./only.js", missing("src/only.js")],
    ["./exact", missing("src/exact")],
    ["./exact.js/", missing("src/exact.js")],
    ["./dir", directory("src/dir")],
    ["./dir/", directory("src/dir")],
    ["./lookalike.js", directory("src/lookalike.js")],
    ["./dir/index.js", resolved("src/dir/index.js")],
    ["./dir/../exact.js", resolved("src/exact.js")],
    ["./%2e/exact.js", resolved("src/exact.js")],
    ["./dir/%2E./exact.js", resolved("src/exact.js")],
    ["./dir//../index.js", resolved("src/dir/index.js")],
    ["./space%20name.js", resolved("src/space name.js")],
    ["./space name.js", resolved("src/space name.js")],
    ["./hash%23name.js", resolved("src/hash#name.js")],
    ["./query%3fname.js", resolved("src/query?name.js")],
    ["./percent%252F.js", resolved("src/percent%2F.js")],
    ["./Caf%C3%A9.js", resolved("src/Café.js")],
    ["./\ud800.js", resolved("src/\ufffd.js")],
    ["./%EF%BF%BD.js", resolved("src/\ufffd.js")],
    ["./\udfff-missing.js", missing("src/\ufffd-missing.js")],
    ["./\ud83e\udd80.js", resolved("src/\u{1f980}.js")],
    ["./case.js", missing("src/case.js")],
    ["./not-a-file.js", missing("src/not-a-file.js")],
    ["./encoded%2fseparator.js", invalid],
    ["./encoded%5Cseparator.js", invalid],
    ["./encoded%2Fdiscarded/../exact.js", resolved("src/exact.js")],
    ["./bad%ZZ.js", invalid],
    ["./bad%FF.js", invalid],
    ["./%ED%A0%80.js", invalid],
    ["./bad%00.js", invalid],
    [".", directory("src")],
    ["..", directory(".")],
    ["../index.js", resolved("index.js")],
    ["../../outside.js", excluded("outside_inventory")],
    ["./local.js", resolved("src/encoded%20folder/local.js"), "src/encoded%20folder/entry.mjs"],
  ];
  withNodeInventory(inventory, (root) => {
    for (const [specifier, expected, from = source] of cases) {
      assert.deepEqual(resolveEsmInventoryTarget(inventory, from, specifier), expected, specifier);
      assert.deepEqual(resolveNodeEsmTarget(root, from, specifier), expected, specifier);
    }
  });
});

test("leaving the inventory is excluded even when a later segment names the mirror", () => {
  withNodeInventory(inventory, (root) => {
    const renamed = join(dirname(root), "renamed # inventory");
    function verify(mirror) {
      const parent = pathToFileURL(join(mirror, source));
      const name = encodeURIComponent(basename(mirror));
      for (const specifier of [`../../${name}/index.js`, `../%2e./${name}/index.js`]) {
        assert.equal(import.meta.resolve(specifier, parent), pathToFileURL(join(mirror, "index.js")).href);
        assert.deepEqual(resolveEsmInventoryTarget(inventory, source, specifier), excluded("outside_inventory"));
        assert.deepEqual(resolveNodeEsmTarget(mirror, source, specifier), excluded("outside_inventory"));
      }
      assert.deepEqual(resolveNodeEsmTarget(mirror, source, "../index.js"), resolved("index.js"));
    }
    verify(root);
    renameSync(root, renamed);
    verify(renamed);
  });
});

test("package options, target formats, and Node URL identities stay distinct", () => {
  const cases = [
    ["./module.cjs", excluded("commonjs_target", "src/module.cjs")],
    ["./view.jsx", excluded("jsx_target", "src/view.jsx")],
    ["external", excluded("bare_specifier")],
    ["#configured", excluded("package_import")],
    ["node:fs", excluded("absolute_or_url")],
    ["./exact.js?mode=1", excluded("url_query")],
    ["./exact.js#anchor?value=1", excluded("url_fragment")],
    ["./exact.js?mode=1#anchor", excluded("url_query_and_fragment")],
    [String.raw`.\exact.js`, excluded("nonportable_spelling")],
  ];
  withNodeInventory(inventory, (root) => {
    for (const [specifier, expected] of cases) {
      assert.deepEqual(resolveEsmInventoryTarget(inventory, source, specifier), expected, specifier);
      assert.deepEqual(resolveNodeEsmTarget(root, source, specifier), expected, specifier);
    }
    const parent = pathToFileURL(join(root, source));
    const plain = new URL(import.meta.resolve("./exact.js", parent));
    const marked = new URL(import.meta.resolve("./exact.js?mode=1#anchor", parent));
    assert.equal(marked.pathname, plain.pathname);
    assert.equal(marked.search, "?mode=1");
    assert.equal(marked.hash, "#anchor");
  });
});

test("symlinked files and directories never enter the source inventory", () => {
  withNodeInventory(inventory, (root) => {
    symlinkSync("exact.js", join(root, "src/link.js"));
    symlinkSync("dir", join(root, "src/linked"), "dir");
    assert.deepEqual(javascriptFilesBelow(root), [...inventory.files].sort());
  });
});
