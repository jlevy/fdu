// Authored class-expression occurrences. Reference agreement is distinct from native parity.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync, readdirSync } from "node:fs";
import { extname, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { isDeepStrictEqual } from "node:util";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import { javascriptExtensions } from "./collect_javascript_module_arrow_oracle.mjs";
import { classifyNativeRun, cohorts, projectOxcModuleArrows } from "./compare_javascript_module_arrows.mjs";
import { convertClassExpressionSpansToBytes, projectClassExpressions } from "./collect_javascript_class_expression_oracle.mjs";

// The source pins are the already registered whole-file populations. These counts
// qualify a separate projection and include all zero-occurrence files.
export const classExpressionExpectations = {
  metabrowser: { expressions: 438, named: 27, directIdentifierBindings: 350, withOwner: 47 },
  eslint: { expressions: 12, named: 11, directIdentifierBindings: 0, withOwner: 0 },
  preact: { expressions: 2, named: 2, directIdentifierBindings: 0, withOwner: 0 },
  node: { expressions: 1, named: 1, directIdentifierBindings: 0, withOwner: 1 },
};

export function projectOxcClassExpressions(oxc, filename, raw) {
  const admitted = projectOxcModuleArrows(oxc, filename, raw);
  if (admitted.status !== "projected") return admitted;
  const source = raw.toString("utf8");
  const { program } = oxc.parseSync(filename, source, {
    lang: "jsx", sourceType: extname(filename) === ".cjs" ? "script" : "module",
  });
  const span = (node) => [node.start, node.end];
  const name = (node) => ({ name: node.name, span: span(node) });
  const kinds = new Set(["var", "let", "const"]);
  const expressions = [];
  const pending = [{ node: program, parent: null, grandparent: null, owner: null }];
  while (pending.length) {
    const { node, parent, grandparent, owner } = pending.pop();
    let enclosing = owner;
    if ((node.type === "FunctionDeclaration" || node.type === "ClassDeclaration") && node.id) {
      enclosing = { kind: node.type === "FunctionDeclaration" ? "function" : "class", ...name(node.id) };
    }
    if (node.type === "ClassExpression") {
      const direct = parent?.type === "VariableDeclarator" && parent.init === node && parent.id.type === "Identifier"
        && grandparent?.type === "VariableDeclaration" && kinds.has(grandparent.kind);
      const binding = direct ? { kind: grandparent.kind, ...name(parent.id) } : null;
      expressions.push({ span: span(node), internalName: node.id ? name(node.id) : null, binding, owner });
    }
    const push = (child) => pending.push({ node: child, parent: node, grandparent: parent, owner: enclosing });
    for (const field of Object.values(node)) {
      if (Array.isArray(field)) {
        for (const child of field) if (typeof child?.type === "string") push(child);
      } else if (typeof field?.type === "string") push(field);
    }
  }
  expressions.sort((left, right) => left.span[0] - right.span[0]);
  convertClassExpressionSpansToBytes(source, expressions);
  const census = { expressions: 0, named: 0, directIdentifierBindings: 0, withOwner: 0 };
  for (const expression of expressions) {
    census.expressions++;
    if (expression.internalName) census.named++;
    if (expression.binding) census.directIdentifierBindings++;
    if (expression.owner) census.withOwner++;
  }
  return { status: "projected", expressions, census };
}

export function compareProjections(reference, second, native) {
  if (reference.status === "source_refused" && second.status === "source_refused"
    && (!native || isDeepStrictEqual(native, { status: "source_refused" }))) {
    return { status: "source_refused", reference, second, native };
  }
  if (reference.status !== "projected" || !isDeepStrictEqual(reference, second)
    || (native && !isDeepStrictEqual(reference, native))) return { status: "disagreement", reference, second, native };
  return { status: native ? "exact" : "reference_exact", expressions: reference.expressions, census: reference.census };
}

export function compareSource(ts, oxc, candidate, path, raw) {
  const reference = projectClassExpressions(ts, path, raw);
  const second = projectOxcClassExpressions(oxc, path, raw);
  const native = candidate ? classifyNativeRun(spawnSync(candidate, ["--class-expressions", "--stdin", path], {
    input: raw, maxBuffer: 16 * 1024 * 1024,
  })) : undefined;
  return compareProjections(reference, second, native);
}

export function compareOriginals(ts, oxc, candidate, cohortName, originals) {
  const counts = classExpressionExpectations[cohortName];
  assert.ok(counts, "Unknown frozen class-expression cohort");
  const cohort = cohorts[cohortName];
  const sorted = [...originals].sort((a, b) => a.path < b.path ? -1 : a.path > b.path ? 1 : 0);
  assert.equal(new Set(sorted.map(({ path }) => path)).size, sorted.length, "Duplicate source path");
  const manifest = createHash("sha256");
  const identities = sorted.map(({ path, raw }) => {
    const sha256 = createHash("sha256").update(raw).digest("hex");
    manifest.update(`${JSON.stringify(path)}\t${sha256}\n`);
    return { path, bytes: raw.length, sha256 };
  });
  const sourceManifestSha256 = manifest.digest("hex");
  assert.equal(sourceManifestSha256, cohort.pin, "Original source inventory differs");
  const files = identities.map((identity, index) => ({
    ...identity, ...compareSource(ts, oxc, candidate, identity.path, sorted[index].raw),
  }));
  const wantedStatus = candidate ? "exact" : "reference_exact";
  const summary = { files: files.length, exactFiles: 0, expressions: 0, named: 0, directIdentifierBindings: 0, withOwner: 0 };
  for (const file of files) if (file.status === wantedStatus) {
    summary.exactFiles++;
    for (const key of Object.keys(counts)) summary[key] += file.census[key];
  }
  const expected = { files: cohort.files, exactFiles: cohort.files, ...counts };
  return {
    schema: 1, projection: "javascript-authored-class-expressions-v1", cohort: cohortName,
    status: isDeepStrictEqual(summary, expected) ? wantedStatus : "disagreement",
    sourceCommit: cohort.commit, sourceManifestSha256,
    frontends: { node: process.version, typescript: ts.version, oxc: "0.95.0", native: candidate ? "0.159.0" : null },
    nativeExecutableSha256: candidate ? createHash("sha256").update(readFileSync(candidate)).digest("hex") : null,
    scope: {
      expressions: "every class expression, anonymous or named, in original source order; outer parentheses excluded from its span",
      internalName: "written class-expression identifier only; never synthesized from a binding or export",
      binding: "immediate identifier and class initializer children of a const/let/var declaration at any depth; no wrapper or assignment inference",
      owner: "nearest enclosing named function or class declaration, identified by its original name anchor; methods, expressions and anonymous declarations do not establish owners",
      grammar: ".js/.mjs/.jsx modules and .cjs scripts with JSX; reuses the Oxc parser and semantic admission checks for arrows",
      exclusions: "class declarations, member projection, inferred names, binding resolution, runtime values and graph admission",
    },
    summary, expected, files,
  };
}

function originalsAt(root) {
  const files = [], pending = [""];
  while (pending.length) {
    const directory = pending.pop();
    for (const entry of readdirSync(join(root, directory), { withFileTypes: true })) {
      const path = directory ? `${directory}/${entry.name}` : entry.name;
      if (entry.isDirectory()) pending.push(path);
      else if (entry.isFile() && javascriptExtensions.has(extname(path))) files.push({ path, raw: readFileSync(join(root, path)) });
    }
  }
  return files;
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [typescript, oxc, candidate, cohort, root, output, ...extra] = process.argv.slice(2);
  assert.ok(typescript && oxc && candidate && cohort && root && output && !extra.length,
    "Usage: node compare_javascript_class_expressions.mjs TYPESCRIPT_DIR OXC_DIR PROBE_OR_DASH COHORT SOURCE_ROOT OUTPUT_JSON_OR_DASH");
  assert.equal(process.version, "v24.18.0");
  const report = compareOriginals(loadTypeScript(typescript), await loadOxc(oxc), candidate === "-" ? null : candidate, cohort, originalsAt(root));
  if (output === "-") console.log(JSON.stringify(report));
  else { writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n"); console.log(JSON.stringify(report.summary)); }
  if (report.status === "disagreement") process.exitCode = 1;
}
