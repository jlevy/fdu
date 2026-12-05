// Strict replay of pinned JSX, TSX, enum, class member key and parameter property witnesses.
import assert from "node:assert/strict";
import { isUtf8 } from "node:buffer";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { writeFileAtomicSync } from "../../../scripts/atomic-write.mjs";
import { loadTypeScript } from "../collect_typescript_declaration_oracle.mjs";
import { requireDialectWitness, validateDialectManifest } from "./dialect-manifest.mjs";

const [scratch, reports, binaries, references, ...extra] = process.argv.slice(2);
assert.ok(scratch && reports && binaries && references && !extra.length,
  "Usage: node compare-dialect-corpora.mjs SCRATCH REPORTS BIN_DIR REFERENCE_NODE_MODULES");

const manifest = JSON.parse(readFileSync(new URL("dialect-corpora.json", import.meta.url), "utf8"));
validateDialectManifest(manifest);
const typescriptPath = resolve(references, "typescript");
const oxcPath = resolve(references, "oxc-parser");
const typescript = loadTypeScript(typescriptPath);
const scripts = fileURLToPath(new URL("../", import.meta.url));
const interfaceMemberExpectations = {
  "radix-tsx": {
    files: 6, exactFiles: 6, filesWithMembers: 3, members: 54, disagreements: 0,
    byKind: { property: 52, method: 2, call: 0, construct: 0, index: 0 },
  },
  "typescript-enums": {
    files: 2, exactFiles: 2, filesWithMembers: 2, members: 2977, disagreements: 0,
    byKind: { property: 1831, method: 1139, call: 4, construct: 0, index: 3 },
  },
};
const enumMemberExpectations = {
  "radix-tsx": {
    files: 6, exactFiles: 6, filesWithMembers: 0, members: 0, withInitializers: 0, disagreements: 0,
    byKeyKind: { identifier: 0, string: 0, computed_string: 0, computed_template: 0 },
  },
  "typescript-enums": {
    files: 2, exactFiles: 2, filesWithMembers: 2, members: 1483, withInitializers: 1012, disagreements: 0,
    byKeyKind: { identifier: 1483, string: 0, computed_string: 0, computed_template: 0 },
  },
};
const heritageExpectations = {
  "radix-tsx": {
    references: 22, withTypeArguments: 3, typeArguments: 6,
    byKind: { class_extends: 0, class_implements: 0, interface_extends: 22 },
  },
  "typescript-enums": {
    references: 550, withTypeArguments: 12, typeArguments: 14,
    byKind: { class_extends: 0, class_implements: 0, interface_extends: 550 },
  },
  "vscode-computed-members": {
    references: 1, withTypeArguments: 1, typeArguments: 1,
    byKind: { class_extends: 0, class_implements: 1, interface_extends: 0 },
  },
};
const aliasExpectations = {
  "radix-tsx": {
    filesWithReferences: 3, aliases: 49, references: 48, qualified: 30, withArguments: 30, argumentItems: 30,
    excluded: { typeQuery: 38, importType: 0, typeofImportType: 0 },
  },
  "typescript-enums": {
    filesWithReferences: 2, aliases: 275, references: 1488, qualified: 374, withArguments: 63, argumentItems: 73,
    excluded: { typeQuery: 0, importType: 0, typeofImportType: 0 },
  },
  "vscode-computed-members": {
    filesWithReferences: 0, aliases: 0, references: 0, qualified: 0, withArguments: 0, argumentItems: 0,
    excluded: { typeQuery: 0, importType: 0, typeofImportType: 0 },
  },
  "typescript-alias-import-types": {
    filesWithReferences: 1, aliases: 5, references: 1, qualified: 0, withArguments: 0, argumentItems: 0,
    excluded: { typeQuery: 0, importType: 2, typeofImportType: 2 },
  },
};
const aliasBindingExpectations = {
  "radix-tsx": {
    segments: 78,
    bindings: { in_file_declaration: 12, alias_type_parameter: 3, source_import_binding: 3, unavailable: 30 },
    segmentBindings: { in_file_declaration: 12, alias_type_parameter: 3, source_import_binding: 33, unavailable: 30 },
    unavailableReasons: { qualified_import_target_out_of_scope: 30 },
  },
  "typescript-enums": {
    segments: 1862,
    bindings: { in_file_declaration: 1445, alias_type_parameter: 31, source_import_binding: 2, unavailable: 10 },
    segmentBindings: { in_file_declaration: 1819, alias_type_parameter: 31, source_import_binding: 2, unavailable: 10 },
    unavailableReasons: { no_authored_symbol: 10 },
  },
  "vscode-computed-members": {
    segments: 0,
    bindings: { in_file_declaration: 0, alias_type_parameter: 0, source_import_binding: 0, unavailable: 0 },
    segmentBindings: { in_file_declaration: 0, alias_type_parameter: 0, source_import_binding: 0, unavailable: 0 },
    unavailableReasons: {},
  },
  "typescript-alias-import-types": {
    segments: 1,
    bindings: { in_file_declaration: 0, alias_type_parameter: 1, source_import_binding: 0, unavailable: 0 },
    segmentBindings: { in_file_declaration: 0, alias_type_parameter: 1, source_import_binding: 0, unavailable: 0 },
    unavailableReasons: {},
  },
};
const aliasParameterExpectations = {
  "radix-tsx": { aliasParameters: 3, otherRootOutcomes: { source_import_binding: 33, in_file_declaration: 12 } },
  "typescript-enums": { aliasParameters: 31, otherRootOutcomes: { source_import_binding: 2, in_file_declaration: 1445, unavailable: 10 } },
  "vscode-computed-members": { aliasParameters: 0, otherRootOutcomes: {} },
  "typescript-alias-import-types": { aliasParameters: 1, otherRootOutcomes: {} },
};
const directTypeExpectations = {
  "radix-tsx": {
    linked: 12, excluded: 36, byTargetKind: { type_alias: 7, interface: 5 },
    exclusions: { alias_parameter: 3, source_import: 3, qualified_reference: 30 },
  },
  "typescript-enums": {
    linked: 1031, excluded: 457, byTargetKind: { type_alias: 155, interface: 874, enum: 2 },
    exclusions: { type_local_scope: 60, qualified_reference: 374, multiple_source_bindings: 5,
      no_direct_type_declaration: 10, alias_parameter: 7, source_import: 1 },
  },
  "vscode-computed-members": { linked: 0, excluded: 0, byTargetKind: {}, exclusions: {} },
  "typescript-alias-import-types": { linked: 0, excluded: 1, byTargetKind: {}, exclusions: { type_local_scope: 1 } },
};
const importedTypeExpectations = {
  "radix-tsx": {
    sourceImports: 3, linked: 0, excluded: 48, byTargetKind: {},
    exclusions: { alias_parameter: 3, nonrelative: 3, same_file_declaration: 12, qualified_reference: 30 },
  },
  "typescript-enums": {
    sourceImports: 1, linked: 0, excluded: 1488, byTargetKind: {},
    exclusions: { type_local_scope: 60, qualified_reference: 374, same_file_declaration: 1031,
      multiple_source_bindings: 5, no_direct_type_declaration: 10, alias_parameter: 7, missing_module: 1 },
  },
  "vscode-computed-members": { sourceImports: 0, linked: 0, excluded: 0, byTargetKind: {}, exclusions: {} },
  "typescript-alias-import-types": { sourceImports: 0, linked: 0, excluded: 1, byTargetKind: {}, exclusions: { type_local_scope: 1 } },
};

function upstreamBytes(cohort, file) {
  const path = file.path.split("/").map(encodeURIComponent).join("/");
  const endpoint = `repos/${cohort.repository}/contents/${path}?ref=${cohort.commit}`;
  const fetched = spawnSync("gh", ["api", "--method", "GET", endpoint], {
    encoding: "utf8", maxBuffer: 2 * 1024 * 1024, timeout: 30_000,
  });
  if (fetched.error) throw fetched.error;
  assert.equal(fetched.status, 0, `${endpoint}: ${fetched.stderr || fetched.signal}`);
  const entry = JSON.parse(fetched.stdout);
  assert.equal(entry.path, file.path);
  assert.equal(entry.type, "file", file.path);
  assert.equal(entry.encoding, "base64", file.path);
  assert.equal(entry.sha, file.gitBlobSha1, file.path);
  assert.equal(entry.size, file.bytes, file.path);
  const raw = Buffer.from(entry.content, "base64");
  assert.equal(raw.length, file.bytes, file.path);
  const gitBlobSha1 = createHash("sha1").update(`blob ${raw.length}\0`).update(raw).digest("hex");
  assert.equal(gitBlobSha1, file.gitBlobSha1, file.path);
  assert.equal(createHash("sha256").update(raw).digest("hex"), file.sha256, file.path);
  return raw;
}

function jsxPresence(filename, raw) {
  const jsx = { element: 0, selfClosingElement: 0, fragment: 0 };
  if (!isUtf8(raw)) return jsx; // Strict replay reports invalid UTF-8 as a failure.
  const source = typescript.createSourceFile(filename, raw.toString("utf8"), typescript.ScriptTarget.Latest);
  const pending = [source];
  while (pending.length) {
    const node = pending.pop();
    if (typescript.isJsxElement(node)) jsx.element++;
    else if (typescript.isJsxSelfClosingElement(node)) jsx.selfClosingElement++;
    else if (typescript.isJsxFragment(node)) jsx.fragment++;
    typescript.forEachChild(node, (child) => { pending.push(child); });
  }
  return jsx;
}

function replayNode(script, args, scratchDir, nodeFlags = []) {
  const env = { ...process.env, TMPDIR: scratchDir };
  delete env.GH_TOKEN;
  delete env.GITHUB_TOKEN;
  const result = spawnSync(process.execPath, [...nodeFlags, join(scripts, script), ...args], { stdio: "inherit", env });
  if (result.error) throw result.error;
  return result.status === 0;
}

function stageSources(cohort, root, measureJsx = false) {
  mkdirSync(root);
  const presence = [];
  for (const file of cohort.files) {
    const raw = upstreamBytes(cohort, file);
    const destination = join(root, file.path);
    mkdirSync(dirname(destination), { recursive: true });
    writeFileAtomicSync(destination, raw);
    if (measureJsx) presence.push({ source: file.path, ...jsxPresence(file.path, raw) });
  }
  return presence;
}

function compareAliasReferences(cohort, root, work) {
  const expected = aliasExpectations[cohort.name];
  assert.ok(expected, `${cohort.name}: missing alias reference expectations`);
  const expectZero = expected.references === 0;
  const receipt = resolve(reports, `${cohort.name}-${expectZero ? "alias-reference-zero" : "alias-references"}.json`);
  const args = [typescriptPath, oxcPath, root, cohort.sourceManifestSha256, receipt];
  if (expectZero) args.push("--expect-zero");
  assert.ok(replayNode("compare_typescript_alias_references.mjs", args, work), `${cohort.name}: written alias references differ`);
  const { summary, expectation } = JSON.parse(readFileSync(receipt));
  assert.equal(expectation, expectZero ? "zero_references" : "positive_references");
  assert.equal(summary.files, cohort.files.length);
  assert.equal(summary.exactFiles, cohort.files.length);
  assert.equal(summary.disagreements, 0);
  const { filesWithReferences, aliases, references, qualified, withArguments, argumentItems, excluded } = summary;
  assert.deepEqual({ filesWithReferences, aliases, references, qualified, withArguments, argumentItems, excluded }, expected);
  const bindingsReceipt = resolve(reports, `${cohort.name}-alias-bindings.json`);
  assert.ok(replayNode("collect_typescript_alias_binding_oracle.mjs",
    [typescriptPath, root, cohort.sourceManifestSha256, receipt, bindingsReceipt], work), `${cohort.name}: alias binding evidence differs`);
  const bindings = JSON.parse(readFileSync(bindingsReceipt));
  assert.equal(bindings.expectation, expectation);
  assert.deepEqual(bindings.summary, {
    files: cohort.files.length, observedFiles: cohort.files.length, aliases, references, qualified,
    ...aliasBindingExpectations[cohort.name],
  });
  const parametersReceipt = resolve(reports, `${cohort.name}-alias-parameters.json`);
  assert.ok(replayNode("compare_typescript_alias_parameters.mjs",
    [oxcPath, root, cohort.sourceManifestSha256, bindingsReceipt, parametersReceipt], work), `${cohort.name}: alias parameter identities differ`);
  const parameters = JSON.parse(readFileSync(parametersReceipt));
  const { aliasParameters, otherRootOutcomes } = aliasParameterExpectations[cohort.name];
  assert.equal(parameters.expectation, expectation);
  assert.deepEqual(parameters.summary, {
    files: cohort.files.length, exactFiles: cohort.files.length, references, roots: references,
    aliasParameters, otherBindings: references - aliasParameters, disagreements: 0, otherRootOutcomes,
  });
  const directReceipt = resolve(reports, `${cohort.name}-direct-type-targets.json`);
  assert.ok(replayNode("compare_typescript_direct_type_targets.mjs",
    [typescriptPath, oxcPath, root, cohort.sourceManifestSha256, bindingsReceipt, directReceipt], work), `${cohort.name}: direct type declaration identities differ`);
  const direct = JSON.parse(readFileSync(directReceipt));
  assert.equal(direct.expectation, expectation);
  assert.deepEqual(direct.summary, {
    files: cohort.files.length, exactFiles: cohort.files.length, references, disagreements: 0,
    ...directTypeExpectations[cohort.name],
  });
  const importedReceipt = resolve(reports, `${cohort.name}-imported-type-targets.json`);
  assert.ok(replayNode("compare_typescript_imported_type_targets.mjs",
    [typescriptPath, oxcPath, root, cohort.sourceManifestSha256, bindingsReceipt, importedReceipt], work), `${cohort.name}: imported type declaration identities differ`);
  const imported = JSON.parse(readFileSync(importedReceipt));
  assert.equal(imported.expectation, expectation);
  assert.deepEqual(imported.summary, {
    files: cohort.files.length, exactFiles: cohort.files.length, references, disagreements: 0,
    ...importedTypeExpectations[cohort.name],
  });
}

function compareCompilerProfileCohort(name, root, inventory, work) {
  const receipt = resolve(reports, name + "-compiler-profile-corpus.json");
  assert.ok(replayNode("compare_typescript_compiler_profile_corpus.mjs", [
    typescriptPath, resolve(binaries, "javascript-probe"), root, inventory, receipt,
  ], work), name + ": compiler-profile comparison could not complete");
  if (process.env.FDU_SWC_COMPILER_PROFILE_ENTITIES === "1") {
    const entities = resolve(reports, name + "-swc-compiler-profile-entities.json");
    assert.ok(replayNode("native-frontends/compiler-profile-entities.mjs", [
      "originals", typescriptPath, resolve(binaries, "javascript-probe"), entities, root, inventory,
    ], work), name + ": SWC compiler-profile entity comparison could not complete");
  }
}

function compareTypeScriptClassExpressionMembers(cohort, root, work) {
  assert.ok(replayNode("compare_typescript_class_expression_members.mjs", [
    typescriptPath, oxcPath, resolve(binaries, "javascript-probe"), cohort.name, root,
    resolve(reports, `${cohort.name}-class-expression-members.json`),
  ], work), `${cohort.name}: plain TypeScript class-expression members differ`);
}

function compareTypeScriptClassExpressionWitnesses(work) {
  const cohort = JSON.parse(readFileSync(new URL("typescript-class-expression-corpus.json", import.meta.url)));
  assert.equal(cohort.schema, 1);
  assert.equal(cohort.name, "typescript-class-expressions");
  assert.equal(cohort.repository, "microsoft/TypeScript");
  assert.match(cohort.commit, /^[a-f0-9]{40}$/u);
  assert.equal(cohort.files.length, 15);
  assert.equal(new Set(cohort.files.map(({ path }) => path)).size, 15);
  for (const { path } of cohort.files) {
    assert.match(path, /^tests\/cases\/conformance\/classes\/classExpressions\/[\w.-]+\.ts$/u);
  }
  const root = join(work, cohort.name);
  stageSources(cohort, root);
  compareTypeScriptClassExpressionMembers(cohort, root, work);
}

function compareTypeScriptClassRootAudit(work) {
  const cohort = JSON.parse(readFileSync(new URL("typescript-class-root-audit.json", import.meta.url)));
  assert.equal(cohort.schema, 1);
  assert.equal(cohort.name, "typescript-class-root");
  assert.equal(cohort.repository, "microsoft/TypeScript");
  const fetched = spawnSync("gh", ["api", "--method", "GET",
    `repos/${cohort.repository}/git/trees/${cohort.directoryTreeSha1}`], { encoding: "utf8", timeout: 30_000 });
  if (fetched.error) throw fetched.error;
  assert.equal(fetched.status, 0, fetched.stderr);
  const tree = JSON.parse(fetched.stdout);
  assert.equal(tree.sha, cohort.directoryTreeSha1);
  assert.equal(tree.truncated, false);
  const members = tree.tree.filter(({ type, path }) => type === "blob" && path.endsWith(".ts"))
    .map(({ path, sha, size }) => ({ path: `${cohort.directory}/${path}`, gitBlobSha1: sha, bytes: size }));
  assert.deepEqual(cohort.files.map(({ path, gitBlobSha1, bytes }) => ({ path, gitBlobSha1, bytes })), members,
    "Class-root audit must include every immediate .ts original in the pinned Git tree");
  assert.equal(members.length, 16);
  const root = join(work, cohort.name);
  stageSources(cohort, root);
  const receipt = resolve(reports, "typescript-class-root-admission-audit.json");
  assert.ok(replayNode("audit_typescript_class_expression_members.mjs", [
    typescriptPath, oxcPath, resolve(binaries, "javascript-probe"), root, receipt,
  ], work), "TypeScript class-root admission audit changed");
  assert.ok(replayNode("test_typescript_class_expression_admission_audit.mjs", [receipt], work),
    "TypeScript class-root audit failure controls failed");
}

function compareTypeScriptCompilerAdmission(work) {
  const registry = JSON.parse(readFileSync(new URL("typescript-class-expression-admission-corpus.json", import.meta.url)));
  assert.equal(registry.schema, 1);
  assert.equal(registry.cohorts.reduce((count, cohort) => count + cohort.files.length, 0), 622);
  // The complete 391-file tbd cohort is replayed by compare-corpora.sh. Reuse the
  // already staged dialect originals and add the entire pinned JSX directory here.
  for (const cohort of registry.cohorts.filter(({ name }) => name !== "tbd")) {
    const root = join(work, cohort.name);
    if (cohort.name === "typescript-jsx-conformance") {
      assert.equal(cohort.files.length, 191);
      assert.equal(cohort.selector, "tsx");
      const fetched = spawnSync("gh", ["api", "--method", "GET",
        `repos/${cohort.repository}/git/trees/${cohort.directoryTreeSha1}`], { encoding: "utf8", timeout: 30_000 });
      if (fetched.error) throw fetched.error;
      assert.equal(fetched.status, 0, fetched.stderr);
      const tree = JSON.parse(fetched.stdout);
      assert.equal(tree.sha, cohort.directoryTreeSha1);
      assert.equal(tree.truncated, false);
      const members = tree.tree.filter(({ type, path }) => type === "blob" && path.endsWith(".tsx"))
        .map(({ path, sha, size }) => ({ path: `${cohort.directory}/${path}`, gitBlobSha1: sha, bytes: size }));
      assert.deepEqual(cohort.files.map(({ path, gitBlobSha1, bytes }) => ({ path, gitBlobSha1, bytes })), members,
        "TSX admission must include every immediate .tsx original in the pinned Git tree");
      stageSources(cohort, root);
    }
    const receipt = resolve(reports, `${cohort.name}-class-expression-compiler-admission.json`);
    assert.ok(replayNode("compare_typescript_class_expression_admission.mjs", [
      typescriptPath, oxcPath, resolve(binaries, "javascript-probe"), cohort.name, root, receipt,
    ], work), `${cohort.name}: TypeScript compiler admission or pinned Oxc observations changed`);
    assert.ok(replayNode("test_typescript_class_expression_compiler_audit.mjs", [receipt], work),
      `${cohort.name}: compiler-admission audit failure controls failed`);
  }
}

function compare(cohort, work) {
  const root = join(work, cohort.name);
  const measureJsx = cohort.witness === "jsx" || cohort.witness === "tsx";
  const presence = stageSources(cohort, root, measureJsx);

  const importName = `${cohort.name}-import-oracle.json`;
  const comparisonName = `${cohort.name}.json`;
  const importOracle = join(work, importName);
  const comparison = join(work, comparisonName);
  assert.ok(replayNode("collect_js_ts_import_oracle.mjs", [oxcPath, root, cohort.language, importOracle], work),
    `${cohort.name}: could not collect written import reference`);
  writeFileAtomicSync(resolve(reports, importName), readFileSync(importOracle));
  const exact = replayNode("compare_js_ts_corpus.mjs", [
    oxcPath, resolve(binaries, "javascript-probe"), root, cohort.language, comparison,
    "--native-probe", "--require-exact", "--authored-entities", "--class-members",
    "--typescript-oracle", typescriptPath,
    "--imports-oracle", importOracle, "--source-manifest-sha256", cohort.sourceManifestSha256,
  ], work);
  const compared = readFileSync(comparison);
  writeFileAtomicSync(resolve(reports, comparisonName), compared);
  const report = JSON.parse(compared);
  assert.equal(report.summary.files, cohort.files.length, cohort.name);
  let swcExact = true;
  if (process.env.FDU_SWC_ORIGINAL_ENTITIES === "1" && exact) {
    const receipt = resolve(reports, `${cohort.name}-swc-entity-parity.json`);
    swcExact = replayNode("native-frontends/entity-corpus.mjs", [
      typescriptPath, resolve(binaries, "javascript-probe"), root, comparison,
      cohort.sourceManifestSha256, receipt,
    ], work);
  }
  if (cohort.name === "preact-jsx") {
    const arrows = resolve(reports, `${cohort.name}-module-arrows.json`);
    assert.ok(replayNode("compare_javascript_module_arrows.mjs", [
      typescriptPath, oxcPath, resolve(binaries, "javascript-probe"), "preact", root, arrows,
    ], work), `${cohort.name}: module-arrow zero witness or excluded binding census differs`);
    assert.ok(replayNode("compare_javascript_class_expressions.mjs", [
      typescriptPath, oxcPath, resolve(binaries, "javascript-probe"), "preact", root,
      resolve(reports, `${cohort.name}-class-expressions.json`),
    ], work), `${cohort.name}: authored class-expression occurrences differ`);
    assert.ok(replayNode("compare_javascript_class_expression_members.mjs", [
      typescriptPath, oxcPath, resolve(binaries, "javascript-probe"), "preact", root,
      resolve(reports, `${cohort.name}-class-expression-members.json`),
    ], work), `${cohort.name}: written class-expression members differ`);
    assert.ok(replayNode("compare_javascript_class_expression_members.mjs", [
      "--async", typescriptPath, oxcPath, resolve(binaries, "javascript-probe"), "preact", root,
      resolve(reports, `${cohort.name}-class-expression-async.json`),
    ], work), `${cohort.name}: authored class-expression method async flags differ`);
    assert.ok(replayNode("compare_javascript_function_expressions.mjs", [
      typescriptPath, oxcPath, resolve(binaries, "javascript-probe"), "preact", root,
      resolve(reports, `${cohort.name}-function-expressions.json`),
    ], work), `${cohort.name}: written function-expression occurrences differ`);
    const demo = {
      path: "demo/mobx.jsx", bytes: 1373,
      gitBlobSha1: "035717ebe7888eddc15e1f3ac6328811a053c3c0",
      sha256: "f91bc036d32958ca26b88542f47d91312b9c6d809fe4d433a0fbb4495ae0ccc5",
    };
    const demoRoot = join(work, "preact-module-arrow-demo");
    const demoFile = join(demoRoot, demo.path);
    mkdirSync(dirname(demoFile), { recursive: true });
    writeFileAtomicSync(demoFile, upstreamBytes(cohort, demo));
    assert.ok(replayNode("compare_javascript_module_arrows.mjs", [
      typescriptPath, oxcPath, resolve(binaries, "javascript-probe"),
      "preact-demo", demoRoot, resolve(reports, "preact-demo-module-arrows.json"),
    ], work), "Preact demo module-arrow positive witness differs");
    const heritage = resolve(reports, `${cohort.name}-class-extends.json`);
    assert.ok(replayNode("compare_javascript_class_extends.mjs", [
      typescriptPath, oxcPath, "jsx", root, cohort.sourceManifestSha256, heritage,
    ], work), `${cohort.name}: written class extends and same-block targets differ`);
    const { summary } = JSON.parse(readFileSync(heritage));
    assert.deepEqual(summary, {
      files: cohort.files.length, exactFiles: cohort.files.length, filesWithReferences: 12, references: 154, linked: 3,
      scopes: { nested_declaration: 152, expression: 2 }, shapes: { identifier: 154 },
      outcomes: { no_class_in_same_scope: 149, outside_class_statement_list: 2, same_file_class: 3 },
      targetOrder: { earlier: 3 }, failures: {},
    });
  }
  if (cohort.name === "radix-tsx") {
    const targets = resolve(reports, "radix-tsx-relative-targets.json");
    assert.ok(replayNode("compare_typescript_relative_targets.mjs", [
      typescriptPath, root, cohort.sourceManifestSha256, importOracle, targets,
    ], work), "Radix relative source targets differ from the compiler");
    const { summary } = JSON.parse(readFileSync(targets));
    assert.equal(summary.files, cohort.files.length);
    assert.equal(summary.written, 65);
    assert.equal(summary.resolved, 3);
  }
  if (cohort.language === "typescript") {
    compareCompilerProfileCohort(cohort.name, root, cohort.sourceManifestSha256, work);
    const heritage = resolve(reports, `${cohort.name}-heritage.json`);
    assert.ok(replayNode("compare_typescript_heritage.mjs", [
      typescriptPath, oxcPath, root, cohort.sourceManifestSha256, heritage,
    ], work), `${cohort.name}: written heritage references differ`);
    const { summary } = JSON.parse(readFileSync(heritage));
    assert.equal(summary.files, cohort.files.length);
    assert.equal(summary.exactFiles, cohort.files.length);
    assert.equal(summary.disagreements, 0);
    const { references, withTypeArguments, typeArguments, byKind } = summary;
    assert.deepEqual({ references, withTypeArguments, typeArguments, byKind }, heritageExpectations[cohort.name]);
    assert.deepEqual(summary.byShape, { identifier: references, qualified_name: 0, expression: 0 });
    assert.deepEqual(summary.excluded, { classExpression: 0, anonymousClass: 0 });
    compareAliasReferences(cohort, root, work);
  }
  if (interfaceMemberExpectations[cohort.name]) {
    const receipt = resolve(reports, `${cohort.name}-interface-members.json`);
    assert.ok(replayNode("compare_typescript_interface_members.mjs", [
      typescriptPath, oxcPath, root, cohort.sourceManifestSha256, receipt,
      "--native-probe", resolve(binaries, "javascript-probe"),
    ], work), `${cohort.name}: native interface members differ`);
    const members = JSON.parse(readFileSync(receipt));
    assert.equal(members.candidate.mode, "native");
    assert.deepEqual(members.summary, interfaceMemberExpectations[cohort.name]);
  }
  if (enumMemberExpectations[cohort.name]) {
    const receipt = resolve(reports, `${cohort.name}-enum-members.json`);
    assert.ok(replayNode("compare_typescript_enum_members.mjs", [
      typescriptPath, oxcPath, root, cohort.sourceManifestSha256, receipt,
      "--native-probe", resolve(binaries, "javascript-probe"),
    ], work), `${cohort.name}: native enum members differ`);
    const members = JSON.parse(readFileSync(receipt));
    assert.equal(members.candidate.mode, "native");
    assert.deepEqual(members.summary, enumMemberExpectations[cohort.name]);
  }
  const jsx = presence.reduce((counts, file) => ({
    element: counts.element + file.element,
    selfClosingElement: counts.selfClosingElement + file.selfClosingElement,
    fragment: counts.fragment + file.fragment,
  }), { element: 0, selfClosingElement: 0, fragment: 0 });
  const authoredKinds = report.authoredEntityComparison.nativeKinds;
  const computed = report.computedClassMemberComparison.summary;
  const parameterProperties = report.parameterPropertyComparison?.summary;
  const jsxCount = jsx.element + jsx.selfClosingElement + jsx.fragment;
  const enums = authoredKinds.enum ?? 0;
  const witnessCounts = {
    jsx: jsxCount, tsx: jsxCount, enum: enums, computed_members: computed.nativeFacts,
    parameter_properties: parameterProperties?.nativeFacts ?? 0,
  };
  const witnesses = {
    schema: 1, cohort: cohort.name, repository: cohort.repository, commit: cohort.commit,
    sourceManifestSha256: report.sourceManifestSha256, files: report.summary.files, bytes: report.summary.bytes,
    exact, authoredKinds, witness: cohort.witness,
    computedMembers: { referenceFacts: computed.nativeFacts, matched: computed.matched },
    ...(parameterProperties ? {
      parameterProperties: { referenceFacts: parameterProperties.nativeFacts, matched: parameterProperties.matched },
    } : {}),
    ...(cohort.witness === "enum" ? { enums } : {}),
    ...(measureJsx ? { jsx, jsxFiles: presence } : {}),
  };
  writeFileAtomicSync(resolve(reports, `${cohort.name}-witnesses.json`), `${JSON.stringify(witnesses, null, 2)}\n`);
  console.log(JSON.stringify({ ...witnesses, jsxFiles: undefined }));
  requireDialectWitness(cohort, witnessCounts[cohort.witness]);
  for (const witness of Object.keys(cohort.additionalWitnesses ?? {})) {
    requireDialectWitness(cohort, witnessCounts[witness], witness);
  }
  if (["typescript-enums", "vscode-computed-members"].includes(cohort.name)) {
    compareTypeScriptClassExpressionMembers(cohort, root, work);
  }
  return exact && swcExact;
}

function compareEsmWitness(work) {
  const cohort = JSON.parse(readFileSync(new URL("javascript-esm-witness.json", import.meta.url), "utf8"));
  const root = join(work, "yocto-queue-esm");
  assert.deepEqual(cohort.files.map(({ path }) => path), ["index.js", "test.js"]);
  stageSources(cohort, root);
  const imports = join(work, "yocto-queue-esm-import-oracle.json");
  const targets = resolve(reports, "yocto-queue-esm-relative-targets.json");
  assert.ok(replayNode("collect_js_ts_import_oracle.mjs", [oxcPath, root, "javascript", imports], work),
    "Could not collect the yocto-queue written facts");
  assert.ok(replayNode("compare_javascript_esm_relative_targets.mjs", [
    typescriptPath, root, cohort.sourceManifestSha256, imports, targets,
  ], work, ["--experimental-import-meta-resolve"]), "Yocto-queue relative targets differ from Node");
  const { summary } = JSON.parse(readFileSync(targets));
  assert.equal(summary.files, 2);
  assert.equal(summary.written, 2);
  assert.equal(summary.compared, 1);
  assert.equal(summary.outcomes.resolved, 1);
  const links = resolve(reports, "yocto-queue-esm-declaration-targets.json");
  assert.ok(replayNode("compare_javascript_esm_declaration_targets.mjs", [
    typescriptPath, oxcPath, root, cohort.sourceManifestSha256, imports, targets, links,
  ], work, ["--experimental-vm-modules", "--experimental-import-meta-resolve"]), "Yocto-queue authored declaration target differs");
  const observed = JSON.parse(readFileSync(links)).summary;
  assert.deepEqual(observed, {
    files: 2, exactFiles: 2, disagreements: 0, syntax: { accepted: 2 },
    moduleOccurrences: { static_import: 2 }, bindings: { default: 2 }, reexportStatements: {},
    outcomes: { path_excluded: 1, linked: 1 }, linkedKinds: { default: 1 }, linkedDeclarationKinds: { class: 1 },
    pathExclusions: { bare_specifier: 1 },
  });
}

function compareAliasImportWitness(work) {
  const cohort = JSON.parse(readFileSync(new URL("typescript-alias-import-witness.json", import.meta.url), "utf8"));
  assert.equal(cohort.schema, 1);
  assert.equal(cohort.name, "typescript-alias-import-types");
  const compiler = manifest.cohorts.find(({ name }) => name === "typescript-enums");
  assert.equal(cohort.repository, compiler.repository);
  assert.equal(cohort.commit, compiler.commit);
  assert.match(cohort.sourceManifestSha256, /^[a-f0-9]{64}$/u);
  assert.equal(cohort.files.length, 3);
  const paths = cohort.files.map(({ path }) => path);
  assert.equal(new Set(paths).size, 3);
  for (const path of paths) assert.match(path, /^tests\/cases\/compiler\/[A-Za-z][\w]*\.ts$/u);
  const root = join(work, cohort.name);
  stageSources(cohort, root);
  compareAliasReferences(cohort, root, work);
  compareCompilerProfileCohort(cohort.name, root, cohort.sourceManifestSha256, work);
}

function compareInterfaceLibraryWitness(work) {
  const root = join(work, "typescript-interface-library");
  mkdirSync(root);
  assert.equal(typescript.version, "5.9.3");
  const filename = "lib.es5.d.ts";
  const raw = readFileSync(resolve(typescriptPath, "lib", filename));
  assert.equal(raw.length, 218439);
  assert.equal(createHash("sha256").update(raw).digest("hex"),
    "c430d44666289dae81f30fa7b2edebf186ecc91a2d4c71266ea6ae76388792e1");
  writeFileAtomicSync(join(root, filename), raw);
  const inventory = "dbba838fbb6cc1d8704219f3ae07fb902480aa635449ad6ae50d5a7a815def2e";
  compareCompilerProfileCohort("typescript-es5", root, inventory, work);
  const receipt = resolve(reports, "typescript-es5-interface-members.json");
  assert.ok(replayNode("compare_typescript_interface_members.mjs", [
    typescriptPath, oxcPath, root, inventory,
    receipt, "--native-probe", resolve(binaries, "javascript-probe"),
  ], work), "TypeScript ES5 library interface members differ");
  const observed = JSON.parse(readFileSync(receipt));
  assert.equal(observed.candidate.mode, "native");
  assert.deepEqual(observed.summary, {
    files: 1, exactFiles: 1, filesWithMembers: 1, members: 827, disagreements: 0,
    byKind: { property: 230, method: 487, call: 22, construct: 70, index: 18 },
  });
}

const work = mkdtempSync(join(resolve(scratch), "fdu-native-dialects-"));
try {
  mkdirSync(reports, { recursive: true });
  compareEsmWitness(work);
  for (const cohort of manifest.cohorts) {
    try {
      if (!compare(cohort, work)) process.exitCode = 1;
    } catch (error) {
      console.error(`${cohort.name}: ${error}`);
      process.exitCode = 1;
    }
  }
  compareAliasImportWitness(work);
  compareInterfaceLibraryWitness(work);
  compareTypeScriptClassExpressionWitnesses(work);
  compareTypeScriptClassRootAudit(work);
  compareTypeScriptCompilerAdmission(work);
} finally {
  rmSync(work, { recursive: true });
}
