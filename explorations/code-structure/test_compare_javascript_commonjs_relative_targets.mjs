import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import {
  assertPinnedCommonJsNode, callLookupExclusion, commonJsInventory,
  resolveCommonJsInventoryTarget, resolveNodeCommonJsTarget, withCommonJsMirror,
} from "./compare_javascript_commonjs_relative_targets.mjs";

assertPinnedCommonJsNode();

test("Node and the closed inventory agree on exact names, suffix priority and directory indexes", () => {
  const source = "src/entry.cjs";
  const inventory = commonJsInventory([
    source, "index.js", "src/index.json", "src/exact", "src/exact.js", "src/order.js", "src/order.json", "src/order.node",
    "src/json.json", "src/json.node", "src/addon.node", "src/suffix.cjs", "src/suffix.cjs.js", "src/esm.mjs", "src/typed.ts",
    "src/dir.js", "src/dir/index.js", "src/dir/index.json", "src/jsonDir/index.json", "src/jsonDir/index.node",
    "src/addonDir/index.node", "src/noIndex/index.cjs", "src/worker/name.ext.js", "src/worker/inside.js",
    "src/with space.js", "src/with%20space.js", "src/with%2Fslash.js", "src/name#tag.js", "src/Café.js",
  ]);
  const resolved = (path, via) => ({ status: "resolved", path, via });
  const missing = (path) => ({ status: "missing", path });
  const cases = [
    ["./exact", resolved("src/exact", "exact")],
    ["./order", resolved("src/order.js", "implicit_extension")],
    ["./order.json", resolved("src/order.json", "exact")],
    ["./json", resolved("src/json.json", "implicit_extension")],
    ["./addon", resolved("src/addon.node", "implicit_extension")],
    ["./suffix.cjs", resolved("src/suffix.cjs", "exact")],
    ["./suffix", missing("src/suffix")],
    ["./esm.mjs", resolved("src/esm.mjs", "exact")],
    ["./esm", missing("src/esm")],
    ["./typed.ts", resolved("src/typed.ts", "exact")],
    ["./typed", missing("src/typed")],
    ["./dir", resolved("src/dir.js", "implicit_extension")],
    ["./dir/", resolved("src/dir/index.js", "directory_index")],
    ["./dir/.", resolved("src/dir/index.js", "directory_index")],
    ["./exact/", missing("src/exact")],
    ["./jsonDir", resolved("src/jsonDir/index.json", "directory_index")],
    ["./addonDir", resolved("src/addonDir/index.node", "directory_index")],
    ["./noIndex", missing("src/noIndex")],
    [".", resolved("src/index.json", "directory_index")],
    ["..", resolved("index.js", "directory_index")],
    ["./worker/..", resolved("src/index.json", "directory_index")],
    ["./worker/name.ext", resolved("src/worker/name.ext.js", "implicit_extension")],
    ["./nonexistent/../worker//inside", resolved("src/worker/inside.js", "implicit_extension")],
    ["./with space", resolved("src/with space.js", "implicit_extension")],
    ["./with%20space", resolved("src/with%20space.js", "implicit_extension")],
    ["./with%2Fslash", resolved("src/with%2Fslash.js", "implicit_extension")],
    ["./name#tag", resolved("src/name#tag.js", "implicit_extension")],
    ["./Café", resolved("src/Café.js", "implicit_extension")],
    ["./missing", missing("src/missing")],
  ];
  withCommonJsMirror(inventory, (mirror) => {
    assert.equal(readFileSync(join(mirror, "src/addon.node")).length, 0);
    for (const [specifier, expected] of cases) {
      assert.deepEqual(resolveCommonJsInventoryTarget(inventory, source, specifier), expected, specifier);
      assert.deepEqual(resolveNodeCommonJsTarget(inventory, mirror, source, specifier), expected, specifier);
    }
  });
});

test("qualified exclusions are explicit for host spelling, packages, and inventory escape", () => {
  const source = "src/entry.cjs";
  const inventory = commonJsInventory([
    source, "index.js", "src/key", "src/Key.js", "src/configured.js", "src/configured/index.js",
    "src/configured/package.json", "src/node_modules/witness/index.js", "src/example/file.js",
  ]);
  const cases = [
    ["", "empty_request"], ["fs", "builtin"], ["node:fs", "builtin"], ["#config", "package_import"],
    ["@example/lookup", "bare_specifier"], ["child", "bare_specifier"], ["/absolute", "absolute_or_url"],
    ["file:///src/index.js", "absolute_or_url"], ["C:\\path", "absolute_or_url"],
    ["../../sources/index.js", "outside_inventory"], ["../..", "outside_inventory"],
    ["./node_modules/witness/index.js", "node_modules_path"],
    ["./configured", "package_configuration"], ["./configured/", "package_configuration"],
    ["./configured/package.json", "package_configuration"], ["./configured/package", "package_configuration"],
    ["./Key", "case_variant"], ["./Example/file", "case_variant"],
    ["./with?query", "nonportable_spelling"], ["./nonportable\\file", "nonportable_spelling"],
    ["./nul.txt", "nonportable_spelling"], ["./space ", "nonportable_spelling"],
    ["./\ud800.js", "nonportable_spelling"], ["./Cafe\u0301.js", "nonportable_spelling"],
    ["./nul\u0000byte", "nonportable_spelling"],
  ];
  withCommonJsMirror(inventory, (mirror) => {
    assert.throws(() => readFileSync(join(mirror, "src/configured/package.json")), { code: "ENOENT" });
    assert.throws(() => readFileSync(join(mirror, "src/node_modules/witness/index.js")), { code: "ENOENT" });
    assert.equal(createRequire(join(mirror, source)).resolve("../../sources/index.js"), join(mirror, "index.js"));
    for (const [specifier, reason] of cases) {
      const expected = { status: "excluded", reason };
      assert.deepEqual(resolveCommonJsInventoryTarget(inventory, source, specifier), expected, specifier);
      assert.deepEqual(resolveNodeCommonJsTarget(inventory, mirror, source, specifier), expected, specifier);
    }
    assert.deepEqual(resolveNodeCommonJsTarget(inventory, mirror, source, "./configured/index.js"), {
      status: "resolved", path: "src/configured/index.js", via: "exact",
    });
  });
  assert.throws(() => commonJsInventory(["dir/file.js", "Dir/File.js"]), /inventory collision/u);
  assert.throws(() => commonJsInventory(["dir", "dir/file.js"]), /inventory collision/u);
  assert.throws(() => commonJsInventory(["../outside.js"]), /Nonportable CommonJS inventory path/u);
});

test("only ordinary quoted requests on the lexical wrapper parameter enter path lookup", () => {
  const call = { binding: "wrapper_parameter", optional: false, arguments: 1, request: { kind: "quoted", specifier: "./x" } };
  assert.equal(callLookupExclusion(call), null);
  for (const [changes, reason] of [
    [{ binding: "local_binding" }, "binding_local_binding"],
    [{ binding: "compiler_unqualified" }, "binding_compiler_unqualified"],
    [{ optional: true }, "optional_call"],
    [{ arguments: 2 }, "argument_arity"],
    [{ request: { kind: "missing" } }, "request_missing"],
    [{ request: { kind: "spread" } }, "request_spread"],
    [{ request: { kind: "expression" } }, "request_expression"],
  ]) assert.equal(callLookupExclusion({ ...call, ...changes }), reason);
});

test("the CLI binds both original inventories and complete occurrence receipts", (t) => {
  const scratch = mkdtempSync(join(tmpdir(), "fdu-commonjs-target-control-"));
  t.after(() => rmSync(scratch, { recursive: true }));
  const root = join(scratch, "sources");
  mkdirSync(root);
  const input = 'require("./asset");\nfunction local(require) { require("./other"); }\n';
  const hash = (value) => createHash("sha256").update(value).digest("hex");
  const source = { path: "entry.js", bytes: Buffer.byteLength(input), sha256: hash(input) };
  writeFileAtomicSync(join(root, source.path), input);
  writeFileAtomicSync(join(root, "asset.json"), "{}\n");
  writeFileAtomicSync(join(root, "other.json"), "{}\n");
  const sourceLine = `${JSON.stringify(source.path)}\t${source.sha256}\n`;
  const sourcePin = hash(sourceLine);
  const jsonHash = hash("{}\n");
  const targetPin = hash(`"asset.json"\t${jsonHash}\n${sourceLine}"other.json"\t${jsonHash}\n`);
  const call = {
    call: [0, 18], callee: [0, 7], optional: false, arguments: 1,
    request: { kind: "quoted", span: [8, 17], raw: '"./asset"', specifier: "./asset" },
  };
  const localStart = input.indexOf('require("./other")');
  const localCall = {
    call: [localStart, localStart + 18], callee: [localStart, localStart + 7], optional: false, arguments: 1,
    request: { kind: "quoted", span: [localStart + 8, localStart + 17], raw: '"./other"', specifier: "./other" },
  };
  const common = { oracle: { typescript: "5.9.3", node: process.version }, sourceManifestSha256: sourcePin };
  const written = {
    ...common, projection: "javascript-commonjs-written-requires", candidateSha256: hash("candidate"),
    summary: { files: 1, exactFiles: 1, calls: 2 }, files: [{ ...source, status: "exact", calls: [call, localCall] }],
  };
  const bindings = {
    ...common, projection: "javascript-commonjs-compiler-bindings",
    summary: { files: 1, observedFiles: 1, calls: 2 },
    files: [{ ...source, status: "observed", calls: [
      { ...call, binding: "wrapper_parameter" }, { ...localCall, binding: "local_binding" },
    ] }],
  };
  const writtenPath = join(scratch, "written.json");
  const bindingsPath = join(scratch, "bindings.json");
  const output = join(scratch, "lookup.json");
  const bindingPayload = JSON.stringify(bindings);
  const writtenPayload = JSON.stringify(written);
  writeFileAtomicSync(writtenPath, writtenPayload);
  writeFileAtomicSync(bindingsPath, bindingPayload);
  const script = fileURLToPath(new URL("compare_javascript_commonjs_relative_targets.mjs", import.meta.url));
  const run = (sourceDigest = sourcePin, targetDigest = targetPin) => spawnSync(process.execPath, [
    script, process.env.TYPESCRIPT_DIR, root, sourceDigest, targetDigest, writtenPath, bindingsPath, output,
  ], { encoding: "utf8" });
  const good = run();
  assert.equal(good.status, 0, good.stderr);
  const report = JSON.parse(readFileSync(output));
  assert.equal(report.bindingReceiptSha256, hash(bindingPayload));
  assert.equal(report.summary.compared, 1);
  assert.equal(report.summary.targetFiles, 3);
  assert.deepEqual(report.files[0].calls[0].reference, { status: "resolved", path: "asset.json", via: "implicit_extension" });
  rmSync(output);
  for (const [result, reason] of [
    [run("0".repeat(64)), /occurrence inventory differs/u],
    [run(sourcePin, "0".repeat(64)), /target inventory differs/u],
  ]) {
    assert.equal(result.status, 1, result.stderr);
    assert.match(result.stderr, reason);
    assert.throws(() => readFileSync(output), { code: "ENOENT" });
  }
  bindings.files[0].calls[0].request = { ...call.request, specifier: "./other" };
  writeFileAtomicSync(bindingsPath, JSON.stringify(bindings));
  const disagreed = run();
  assert.equal(disagreed.status, 1, disagreed.stderr);
  assert.match(disagreed.stderr, /Written calls disagree/u);
  const forged = { ...call, request: { ...call.request, raw: '"./other"', specifier: "./other" } };
  written.files[0].calls[0] = forged;
  bindings.files[0].calls[0] = { ...forged, binding: "wrapper_parameter" };
  writeFileAtomicSync(writtenPath, JSON.stringify(written));
  writeFileAtomicSync(bindingsPath, JSON.stringify(bindings));
  const forgedRequest = run();
  assert.equal(forgedRequest.status, 1, forgedRequest.stderr);
  assert.match(forgedRequest.stderr, /disagree with the original source/u);
  assert.throws(() => readFileSync(output), { code: "ENOENT" });
  writeFileAtomicSync(writtenPath, writtenPayload);
  bindings.files[0].calls[0] = { ...call, binding: "wrapper_parameter" };
  bindings.files[0].calls[1] = { ...localCall, binding: "wrapper_parameter" };
  writeFileAtomicSync(bindingsPath, JSON.stringify(bindings));
  const forgedBinding = run();
  assert.equal(forgedBinding.status, 1, forgedBinding.stderr);
  assert.match(forgedBinding.stderr, /disagree with the original source/u);
  assert.throws(() => readFileSync(output), { code: "ENOENT" });
  writeFileAtomicSync(bindingsPath, bindingPayload);
  symlinkSync("asset.json", join(root, "alias.json"));
  const linked = run();
  assert.equal(linked.status, 1, linked.stderr);
  assert.match(linked.stderr, /Expected a regular CommonJS inventory file/u);
  assert.throws(() => readFileSync(output), { code: "ENOENT" });
});
