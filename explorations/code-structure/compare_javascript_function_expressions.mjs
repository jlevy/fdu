// Exact occurrence comparison over original files; reference-only runs make no native claim.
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
import { compareProjections } from "./compare_javascript_class_expressions.mjs";
import { convertFunctionExpressionSpansToBytes, projectFunctionExpressions } from "./collect_javascript_function_expression_oracle.mjs";

export { compareProjections };
const expectations = {
  metabrowser: { expressions: 10713, named: 60, async: 30, generator: 0, asyncGenerator: 0, directIdentifierBindings: 14, withOwner: 1109, excludedMethodFunctions: 6831, arrows: 16370 },
  eslint: { expressions: 73, named: 14, async: 0, generator: 5, asyncGenerator: 0, directIdentifierBindings: 0, withOwner: 19, excludedMethodFunctions: 1532, arrows: 1010 },
  preact: { expressions: 1, named: 0, async: 0, generator: 0, asyncGenerator: 0, directIdentifierBindings: 0, withOwner: 1, excludedMethodFunctions: 391, arrows: 315 },
  node: { expressions: 19, named: 2, async: 0, generator: 0, asyncGenerator: 0, directIdentifierBindings: 0, withOwner: 0, excludedMethodFunctions: 108, arrows: 51 },
};

function functionKeywordSpan(source, node, comments) {
  let start = node.start;
  if (node.async) {
    assert.equal(source.slice(start, start + 5), "async");
    start += 5;
    // Only parser-reported comments and whitespace between the parsed async
    // modifier and the next header token are skipped. Never search a function body.
    while (start < node.body.start) {
      if (comments.has(start)) start = comments.get(start);
      else if (/\s/u.test(source[start])) start++;
      else break;
    }
  }
  assert.ok(start + 8 <= node.body.start, "function keyword must precede its body");
  assert.equal(source.slice(start, start + 8), "function");
  return [start, start + 8];
}

export function projectOxcFunctionExpressions(oxc, filename, raw) {
  const admitted = projectOxcModuleArrows(oxc, filename, raw);
  if (admitted.status !== "projected") return admitted;
  const source = raw.toString("utf8");
  const parsed = oxc.parseSync(filename, source, {
    lang: "jsx", sourceType: extname(filename) === ".cjs" ? "script" : "module", preserveParens: true,
  });
  const comments = new Map(parsed.comments.map(({ start, end }) => [start, end]));
  const span = (node) => [node.start, node.end], name = (node) => ({ name: node.name, span: span(node) });
  const expressions = [];
  const census = { expressions: 0, named: 0, async: 0, generator: 0, asyncGenerator: 0,
    directIdentifierBindings: 0, withOwner: 0, excludedMethodFunctions: 0, arrows: 0 };
  const pending = [{ node: parsed.program, parent: null, grandparent: null, owner: null }];
  while (pending.length) {
    const { node, parent, grandparent, owner } = pending.pop();
    let enclosing = owner;
    if ((node.type === "FunctionDeclaration" || node.type === "ClassDeclaration") && node.id) {
      enclosing = { kind: node.type === "FunctionDeclaration" ? "function" : "class", ...name(node.id) };
    }
    if (node.type === "ArrowFunctionExpression") census.arrows++;
    if (node.type === "FunctionExpression") {
      const method = parent?.value === node && (parent.type === "MethodDefinition"
        || (parent.type === "Property" && (parent.method || parent.kind === "get" || parent.kind === "set")));
      if (method) census.excludedMethodFunctions++;
      else {
        const direct = parent?.type === "VariableDeclarator" && parent.init === node && parent.id.type === "Identifier"
          && grandparent?.type === "VariableDeclaration" && ["var", "let", "const"].includes(grandparent.kind);
        expressions.push({ span: span(node), bodySpan: span(node.body), functionKeywordSpan: functionKeywordSpan(source, node, comments),
          async: node.async, generator: node.generator, internalName: node.id ? name(node.id) : null,
          binding: direct ? { kind: grandparent.kind, ...name(parent.id) } : null, owner });
      }
    }
    const push = (child) => pending.push({ node: child, parent: node, grandparent: parent, owner: enclosing });
    for (const field of Object.values(node)) {
      if (Array.isArray(field)) {
        for (const child of field) if (typeof child?.type === "string") push(child);
      } else if (typeof field?.type === "string") push(field);
    }
  }
  expressions.sort((a, b) => a.span[0] - b.span[0]);
  convertFunctionExpressionSpansToBytes(source, expressions);
  for (const row of expressions) {
    census.expressions++;
    if (row.internalName) census.named++;
    if (row.async) census.async++;
    if (row.generator) census.generator++;
    if (row.async && row.generator) census.asyncGenerator++;
    if (row.binding) census.directIdentifierBindings++;
    if (row.owner) census.withOwner++;
  }
  return { status: "projected", expressions, census };
}

export function compareSource(ts, oxc, candidate, path, raw) {
  const reference = projectFunctionExpressions(ts, path, raw);
  const second = projectOxcFunctionExpressions(oxc, path, raw);
  const native = candidate ? classifyNativeRun(spawnSync(candidate, ["--function-expressions", "--stdin", path], {
    input: raw, maxBuffer: 16 * 1024 * 1024,
  })) : undefined;
  return compareProjections(reference, second, native);
}

export function compareOriginals(ts, oxc, candidate, cohortName, originals) {
  const counts = expectations[cohortName];
  assert.ok(counts, "Unknown frozen function-expression cohort");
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
  const summary = { files: files.length, exactFiles: 0, ...Object.fromEntries(Object.keys(counts).map((key) => [key, 0])) };
  for (const file of files) if (file.status === wantedStatus) {
    summary.exactFiles++;
    for (const key of Object.keys(counts)) summary[key] += file.census[key];
  }
  const expected = { files: cohort.files, exactFiles: cohort.files, ...counts };
  return {
    schema: 1, projection: "javascript-authored-function-expressions-v1", cohort: cohortName,
    status: isDeepStrictEqual(summary, expected) ? wantedStatus : "disagreement",
    sourceCommit: cohort.commit, sourceManifestSha256,
    frontends: { node: process.version, typescript: ts.version, oxc: "0.95.0", native: candidate ? "0.159.0" : null },
    nativeExecutableSha256: candidate ? createHash("sha256").update(readFileSync(candidate)).digest("hex") : null,
    scope: {
      expressions: "every written function expression in source order, including anonymous/async/generator forms; outer parentheses excluded",
      spans: "original expression, braced body and authored function keyword; internal name is never inferred from binding or export",
      binding: "immediate identifier and function initializer children of var/let/const at any depth; no wrapper or assignment inference",
      owner: "nearest enclosing named function/class declaration by syntax containment; methods, expressions and anonymous declarations do not establish owners",
      grammar: ".js/.mjs/.jsx modules and .cjs scripts with JSX; existing arrow admission checks; general parser early-error equivalence unqualified",
      witnesses: "Preact has one expression in a JSX original; JSX markup expressions and async generators have held-out controls but zero original witnesses",
      exclusions: "function declarations, Oxc method function values, arrows, binding resolution and graph admission",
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
    "Usage: node compare_javascript_function_expressions.mjs TYPESCRIPT_DIR OXC_DIR PROBE_OR_DASH COHORT SOURCE_ROOT OUTPUT_JSON_OR_DASH");
  assert.equal(process.version, "v24.18.0");
  const report = compareOriginals(loadTypeScript(typescript), await loadOxc(oxc), candidate === "-" ? null : candidate, cohort, originalsAt(root));
  if (output === "-") console.log(JSON.stringify(report));
  else { writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n"); console.log(JSON.stringify(report.summary)); }
  if (report.status === "disagreement") process.exitCode = 1;
}
