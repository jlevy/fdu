// Exact finite arrow-binding comparison; reference-only runs never claim native parity.
import assert from "node:assert/strict";
import { isUtf8 } from "node:buffer";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync, readdirSync } from "node:fs";
import { extname, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { isDeepStrictEqual } from "node:util";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import { javascriptExtensions, projectModuleArrows } from "./collect_javascript_module_arrow_oracle.mjs";

// The full pinned source populations include zero-record files and vendored originals.
export const cohorts = {
  metabrowser: { commit: "0047ed0abd7037421d2295b3165a7b24de5b912f", pin: "8f17fc6ca1b6897258b773af1e62f93307732e3f84f9d7500a6b7f8bd3aa4f41", files: 538, arrows: 318, totalArrows: 16370, directBindings: 1689 },
  eslint: { commit: "e2772811a8595d161870835ff04822b25a2cdf45", pin: "83a1f0efec9fd923f15de15990801540e3efbec782e968dcd446df737d1e5428", files: 392, arrows: 0, totalArrows: 1010, directBindings: 1 },
  preact: { commit: "05d9e9bfbf89fd0e9d2121f7b8eb92982fcc1295", pin: "3bde28d86894d1623e66cefb309df4d76ea844bc6efad0c5f4b01b80df2e694b", files: 12, arrows: 0, totalArrows: 315, directBindings: 35 },
  "preact-demo": { commit: "05d9e9bfbf89fd0e9d2121f7b8eb92982fcc1295", pin: "855f359d7d543dc25856e2586735c6bfcd6708ce486cd4959b90692e0f679bce", files: 1, arrows: 1, totalArrows: 5, directBindings: 1 },
  node: { commit: "20da4aeadabc5b0a01e3fcf520f91df8285c68a2", pin: "bebfc2f2595cef0a410228d947b847726919d438fc8a9c35504fdc408fb60362", files: 3, arrows: 1, totalArrows: 51, directBindings: 4 },
};

const restrictedContext = { allowAwait: false, allowYield: false };
const functionKinds = new Set(["FunctionDeclaration", "FunctionExpression", "ArrowFunctionExpression"]);

// ESTree represents method functions separately from their evaluated keys. Only
// the body receives the function's async/generator permissions; defaults do not.
function childContext(node, child, context) {
  if (node.type === "StaticBlock" || (node.type === "PropertyDefinition" && child === node.value)) {
    return restrictedContext;
  }
  if (functionKinds.has(node.type)) {
    if (node.params.includes(child)) return restrictedContext;
    if (child === node.body) return { allowAwait: node.async, allowYield: node.generator };
  }
  return context;
}

// Inspect binding positions in ESTree patterns. Property keys and default
// initializer expressions can reference an import without declaring it.
function bindsImport(pattern, names) {
  const patterns = [pattern];
  while (patterns.length) {
    const node = patterns.pop();
    switch (node?.type) {
      case "Identifier":
        if (names.has(node.name)) return true;
        break;
      case "RestElement":
        patterns.push(node.argument);
        break;
      case "AssignmentPattern":
        patterns.push(node.left);
        break;
      case "ArrayPattern":
        for (const child of node.elements) patterns.push(child);
        break;
      case "ObjectPattern":
        for (const property of node.properties) {
          patterns.push(property.type === "RestElement" ? property.argument : property.value);
        }
        break;
    }
  }
  return false;
}

// Oxc 0.95's ESTree diagnostics omit some import-binding conflicts. Collect
// local import bindings, then visit the statements that can bind names in
// the module. Nested lexical scopes contribute only hoisted var bindings.
function hasImportBindingConflict(program) {
  const names = new Set();
  for (const statement of program.body) {
    if (statement.type !== "ImportDeclaration") continue;
    for (const { local } of statement.specifiers) {
      if (names.has(local.name)) return true;
      names.add(local.name);
    }
  }
  if (!names.size) return false;

  const pending = program.body.map((node) => [node, true]);
  while (pending.length) {
    const [node, moduleStatement] = pending.pop();
    switch (node?.type) {
      case "VariableDeclaration":
        if ((moduleStatement || node.kind === "var") &&
            node.declarations.some(({ id }) => bindsImport(id, names))) return true;
        break;
      case "FunctionDeclaration":
      case "ClassDeclaration":
        if (moduleStatement && node.id && names.has(node.id.name)) return true;
        break;
      case "ExportNamedDeclaration":
      case "ExportDefaultDeclaration":
        pending.push([node.declaration, moduleStatement]);
        break;
      case "BlockStatement":
        for (const statement of node.body) pending.push([statement, false]);
        break;
      case "IfStatement":
        pending.push([node.consequent, false], [node.alternate, false]);
        break;
      case "SwitchStatement":
        for (const arm of node.cases) {
          for (const statement of arm.consequent) pending.push([statement, false]);
        }
        break;
      case "TryStatement":
        pending.push([node.block, false], [node.handler?.body, false], [node.finalizer, false]);
        break;
      case "ForStatement":
        pending.push([node.init, false], [node.body, false]);
        break;
      case "ForOfStatement":
      case "ForInStatement":
        pending.push([node.left, false], [node.body, false]);
        break;
      case "LabeledStatement":
      case "WhileStatement":
      case "DoWhileStatement":
        pending.push([node.body, false]);
        break;
    }
  }
  return false;
}

/** Keep parser options, whole-source admission and the accepted AST together. */
export function admitOxcJavaScript(oxc, filename, raw, options = {}) {
  if (!javascriptExtensions.has(extname(filename)) || !Buffer.isBuffer(raw) || !isUtf8(raw)) {
    return { status: "source_refused", diagnostics: ["Expected original UTF-8 JavaScript bytes"] };
  }
  const source = raw.toString("utf8");
  const script = extname(filename) === ".cjs";
  const parsed = oxc.parseSync(filename, source, {
    ...options, lang: "jsx", sourceType: script ? "script" : "module", showSemanticErrors: true,
  });
  if (parsed.errors.length) return { status: "source_refused", diagnostics: parsed.errors };
  if (!script && hasImportBindingConflict(parsed.program)) {
    return { status: "source_refused", diagnostics: ["Import binding is redeclared"] };
  }
  const kinds = new Set(["var", "let", "const"]);
  const moduleDeclarations = new Set(["ImportDeclaration", "ExportNamedDeclaration", "ExportDefaultDeclaration", "ExportAllDeclaration"]);
  const census = { arrows: 0, directIdentifierBindings: 0 };
  const pending = [{ node: parsed.program, parent: null, context: { ...restrictedContext, allowAwait: !script } }];
  while (pending.length) {
    const { node, parent, context } = pending.pop();
    // Oxc 0.95 accepts some static imports in script grammar, even in nested blocks.
    // Check its ESTree placement independently; dynamic import is an expression.
    if (moduleDeclarations.has(node.type) && (script || parent?.type !== "Program")) {
      return { status: "source_refused", diagnostics: ["Module declaration outside module body"] };
    }
    const awaits = node.type === "AwaitExpression" || (node.type === "ForOfStatement" && node.await)
      || (node.type === "VariableDeclaration" && node.kind === "await using");
    if (awaits && !context.allowAwait) {
      return { status: "source_refused", diagnostics: ["Await outside async context"] };
    }
    if (node.type === "YieldExpression" && !context.allowYield) {
      return { status: "source_refused", diagnostics: ["Yield outside generator body"] };
    }
    if (node.type === "ArrowFunctionExpression") census.arrows++;
    if (node.type === "VariableDeclaration" && kinds.has(node.kind)) {
      census.directIdentifierBindings += node.declarations.filter(({ id, init }) =>
        id.type === "Identifier" && init?.type === "ArrowFunctionExpression").length;
    }
    for (const field of Object.values(node)) {
      if (Array.isArray(field)) {
        for (const child of field) if (typeof child?.type === "string") {
          pending.push({ node: child, parent: node, context: childContext(node, child, context) });
        }
      } else if (typeof field?.type === "string") {
        pending.push({ node: field, parent: node, context: childContext(node, field, context) });
      }
    }
  }
  return { status: "admitted", source, parsed, arrowCensus: census };
}

/** Oxc 0.95's ESTree reference is independent of TypeScript's tree and traversal. */
export function projectOxcModuleArrows(oxc, filename, raw) {
  const admitted = admitOxcJavaScript(oxc, filename, raw);
  if (admitted.status !== "admitted") return admitted;
  const { source, parsed, arrowCensus: census } = admitted;
  const byte = (position) => Buffer.byteLength(source.slice(0, position));
  const span = (node) => [byte(node.start), byte(node.end)];
  const kinds = new Set(["var", "let", "const"]);
  const arrows = [];
  for (const statement of parsed.program.body) {
    const exported = statement.type === "ExportNamedDeclaration";
    const node = exported ? statement.declaration : statement;
    if (node?.type !== "VariableDeclaration" || !kinds.has(node.kind)) continue;
    for (const { id, init } of node.declarations) {
      if (id.type !== "Identifier" || init?.type !== "ArrowFunctionExpression") continue;
      arrows.push({ kind: node.kind, name: id.name, nameSpan: span(id), arrowSpan: span(init),
        bodySpan: span(init.body), async: init.async, exported });
    }
  }
  return { status: "projected", arrows, census };
}

export function compareSource(ts, oxc, candidate, path, raw) {
  const reference = projectModuleArrows(ts, path, raw);
  const second = projectOxcModuleArrows(oxc, path, raw);
  let native;
  if (candidate) {
    const run = spawnSync(candidate, ["--module-arrows", "--stdin", path], { input: raw, maxBuffer: 16 * 1024 * 1024 });
    native = classifyNativeRun(run);
  }
  return compareProjections(reference, second, native);
}

/** The process status determines admission. An exit-zero payload carries facts only. */
export function classifyNativeRun(run) {
  if (run.error) throw run.error;
  if (run.status === 2 && !run.stdout.length) return { status: "source_refused" };
  if (run.status !== 0) {
    return { status: "candidate_failed", exitCode: run.status, stderr: run.stderr.toString() };
  }
  try {
    const payload = JSON.parse(run.stdout);
    assert.ok(payload && typeof payload === "object" && !Array.isArray(payload) && !Object.hasOwn(payload, "status"));
    return { status: "projected", ...payload };
  } catch {
    return { status: "invalid_output", stderr: run.stderr.toString() };
  }
}

/** Keep a malformed, partial or differently ordered candidate from passing the gate. */
export function compareProjections(reference, second, native) {
  if (reference.status === "source_refused" && second.status === "source_refused"
    && (!native || isDeepStrictEqual(native, { status: "source_refused" }))) {
    return { status: "source_refused", reference, second, native };
  }
  if (reference.status !== "projected" || !isDeepStrictEqual(reference, second)
    || (native && !isDeepStrictEqual(reference, native))) return { status: "disagreement", reference, second, native };
  return { status: native ? "exact" : "reference_exact", arrows: reference.arrows, census: reference.census };
}

/** Accept byte-bearing originals so Git blobs can be replayed without staging files. */
export function compareOriginals(ts, oxc, candidate, cohortName, originals) {
  const cohort = cohorts[cohortName];
  assert.ok(cohort, "Unknown frozen JavaScript arrow cohort");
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
  const summary = { files: files.length, exactFiles: 0, arrows: 0, totalArrows: 0, directBindings: 0 };
  for (const file of files) if (file.status === wantedStatus) {
    summary.exactFiles++; summary.arrows += file.arrows.length;
    summary.totalArrows += file.census.arrows; summary.directBindings += file.census.directIdentifierBindings;
  }
  const expected = { files: cohort.files, exactFiles: cohort.files, arrows: cohort.arrows,
    totalArrows: cohort.totalArrows, directBindings: cohort.directBindings };
  return {
    schema: 1, projection: "javascript-direct-module-arrow-bindings-v1", cohort: cohortName,
    status: isDeepStrictEqual(summary, expected) ? wantedStatus : "disagreement",
    sourceCommit: cohort.commit, sourceManifestSha256,
    frontends: { node: process.version, typescript: ts.version, oxc: "0.95.0", native: candidate ? "0.159.0" : null },
    nativeExecutableSha256: candidate ? createHash("sha256").update(readFileSync(candidate)).digest("hex") : null,
    scope: {
      grammar: ".js/.mjs/.jsx modules and .cjs scripts; JSX enabled; no CommonJS wrapper",
      diagnostics: "Oxc parser and semantic diagnostics plus scoped await, yield, using, module-placement and import-binding checks; Node witnesses the plain-JavaScript held-out cases",
      admission: "immediate identifier and arrow initializer children of a direct source variable statement, optionally named-exported",
      parentheses: "initializer wrappers excluded; expression-body parentheses retained",
      jsx: "labelled positive controls; the 12 pinned Preact test originals have zero module bindings; the separate pinned demo original has one",
      exclusions: "nested, block, loop, callback, property, assignment, destructuring and default-export arrows; type inference and runtime values",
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
    "Usage: node compare_javascript_module_arrows.mjs TYPESCRIPT_DIR OXC_DIR PROBE_OR_DASH COHORT SOURCE_ROOT OUTPUT_JSON_OR_DASH");
  assert.equal(process.version, "v24.18.0");
  const report = compareOriginals(loadTypeScript(typescript), await loadOxc(oxc), candidate === "-" ? null : candidate, cohort, originalsAt(root));
  if (output === "-") console.log(JSON.stringify(report));
  else { writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n"); console.log(JSON.stringify(report.summary)); }
  if (report.status === "disagreement") process.exitCode = 1;
}
