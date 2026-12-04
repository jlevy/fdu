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

function compare(cohort, work) {
  const root = join(work, cohort.name);
  mkdirSync(root);
  const measureJsx = cohort.witness === "jsx" || cohort.witness === "tsx";
  const presence = [];
  for (const file of cohort.files) {
    const raw = upstreamBytes(cohort, file);
    const destination = join(root, file.path);
    mkdirSync(dirname(destination), { recursive: true });
    writeFileAtomicSync(destination, raw);
    if (measureJsx) presence.push({ source: file.path, ...jsxPresence(file.path, raw) });
  }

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
  return exact;
}

function compareEsmWitness(work) {
  const cohort = JSON.parse(readFileSync(new URL("javascript-esm-witness.json", import.meta.url), "utf8"));
  const root = join(work, "yocto-queue-esm");
  mkdirSync(root);
  assert.deepEqual(cohort.files.map(({ path }) => path), ["index.js", "test.js"]);
  for (const file of cohort.files) {
    writeFileAtomicSync(join(root, file.path), upstreamBytes(cohort, file));
  }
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
} finally {
  rmSync(work, { recursive: true });
}
