// Independent whole-original class-expression-member comparison (fdu-h47g).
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
import { cohorts, projectOxcModuleArrows } from "./compare_javascript_module_arrows.mjs";
import { classExpressionExpectations } from "./compare_javascript_class_expressions.mjs";
import { materializeExpressionMembers, projectClassExpressionMembers } from "./collect_javascript_class_expression_members_oracle.mjs";

// Frozen only after all three projections agreed on every registered original.
const memberExpectations = {
  metabrowser: { zeroExpressionFiles: 445, members: 2904, computedMembers: 4, staticMembers: 57,
    staticBlocks: 559, otherMembers: 0, zeroMemberExpressions: 14 },
  eslint: { zeroExpressionFiles: 380, members: 50, computedMembers: 0, staticMembers: 0,
    staticBlocks: 0, otherMembers: 0, zeroMemberExpressions: 0 },
  preact: { zeroExpressionFiles: 10, members: 6, computedMembers: 0, staticMembers: 1,
    staticBlocks: 0, otherMembers: 0, zeroMemberExpressions: 0 },
  node: { zeroExpressionFiles: 2, members: 1, computedMembers: 0, staticMembers: 0,
    staticBlocks: 0, otherMembers: 0, zeroMemberExpressions: 0 },
};

// Independently counted with both pinned references before the native facet existed.
const methodAsyncExpectations = {
  metabrowser: { methods: 2283, asyncMethods: 43 },
  eslint: { methods: 38, asyncMethods: 0 },
  preact: { methods: 4, asyncMethods: 0 },
  node: { methods: 0, asyncMethods: 0 },
};

export function projectOxcClassExpressionMembers(oxc, filename, raw, { includeMethodAsync = false } = {}) {
  const admitted = projectOxcModuleArrows(oxc, filename, raw);
  if (admitted.status !== "projected") return admitted;
  const source = raw.toString("utf8");
  const { program } = oxc.parseSync(filename, source, {
    lang: "jsx", sourceType: extname(filename) === ".cjs" ? "script" : "module",
  });
  const span = (node) => [node.start, node.end];
  const expressions = [];
  const pending = [program];
  while (pending.length) {
    const node = pending.pop();
    if (node.type === "ClassExpression") {
      const expression = {
        span: span(node), internalName: node.id ? { name: node.id.name, span: span(node.id) } : null,
        members: [], staticBlocks: [], otherMembers: [],
      };
      for (const member of node.body.body) {
        if (member.type === "StaticBlock") { expression.staticBlocks.push(span(member)); continue; }
        if (member.type === "EmptyStatement") continue;
        let kind;
        if (member.type === "MethodDefinition") {
          kind = { constructor: "constructor", method: "method", get: "getter", set: "setter" }[member.kind];
        } else if (member.type === "PropertyDefinition" || member.type === "AccessorProperty") kind = "field";
        const key = member.key;
        const supportedKey = key && (member.computed || new Set([
          "Identifier", "PrivateIdentifier", "Literal",
        ]).has(key.type));
        if (!kind || !supportedKey) { expression.otherMembers.push(span(member)); continue; }
        expression.members.push({
          kind, start: key.start, end: key.end, owner: node.start,
          static: member.static, computed: member.computed,
          ...(includeMethodAsync && kind === "method" ? { async: member.value.async } : {}),
        });
      }
      expressions.push(expression);
    }
    for (const field of Object.values(node)) {
      if (Array.isArray(field)) {
        for (const child of field) if (typeof child?.type === "string") pending.push(child);
      } else if (typeof field?.type === "string") pending.push(field);
    }
  }
  return materializeExpressionMembers(source, expressions, { includeMethodAsync });
}

export function classifyNativeRun(run) {
  const text = (value) => Buffer.isBuffer(value) ? value.toString() : value ?? "";
  const stdout = text(run.stdout), stderr = text(run.stderr);
  if (run.error || run.signal || ![0, 2].includes(run.status)) {
    return { status: "candidate_failed", reason: run.error?.message ?? run.signal ?? `exit ${run.status}`, stdout, stderr };
  }
  if (run.status === 2) {
    return stdout === "" && stderr.trim() ? { status: "source_refused", stderr }
      : { status: "invalid_output", stdout, stderr };
  }
  try {
    const payload = JSON.parse(stdout);
    assert.equal(stderr, "");
    assert.ok(payload && !Array.isArray(payload) && typeof payload === "object");
    assert.deepEqual(Object.keys(payload).sort(), ["census", "expressions"]);
    assert.ok(Array.isArray(payload.expressions) && payload.census && typeof payload.census === "object");
    return { status: "projected", ...payload };
  } catch { return { status: "invalid_output", stdout, stderr }; }
}

export function compareProjections(reference, second, native) {
  const nativeRefused = !native || (
    typeof native.stderr === "string" && native.stderr.trim() !== ""
    && isDeepStrictEqual(native, { status: "source_refused", stderr: native.stderr })
  );
  if (reference.status === "source_refused" && second.status === "source_refused" && nativeRefused) {
    return { status: "source_refused", reference, second, native };
  }
  if (reference.status !== "projected" || !isDeepStrictEqual(reference, second)
    || (native && !isDeepStrictEqual(reference, native))) {
    return { status: "disagreement", reference, second, native };
  }
  if (reference.census.otherMembers !== 0) return { status: "unprojected_members", reference, second, native };
  return { status: native ? "exact" : "reference_exact", expressions: reference.expressions, census: reference.census };
}

export function compareSource(ts, oxc, candidate, filename, raw, options = {}) {
  const reference = projectClassExpressionMembers(ts, filename, raw, options);
  const second = projectOxcClassExpressionMembers(oxc, filename, raw, options);
  const mode = options.includeMethodAsync ? "--class-expression-async" : "--class-expression-members";
  const native = candidate ? classifyNativeRun(spawnSync(candidate, [mode, "--stdin", filename], {
    input: raw, timeout: 30_000, maxBuffer: 16 * 1024 * 1024,
  })) : undefined;
  return compareProjections(reference, second, native);
}

export function compareOriginals(ts, oxc, candidate, cohortName, originals, options = {}) {
  const cohort = cohorts[cohortName], carriers = classExpressionExpectations[cohortName];
  assert.ok(cohort && carriers, "Unknown frozen class-expression-member cohort");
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
  const executableSha256 = candidate ? createHash("sha256").update(readFileSync(candidate)).digest("hex") : null;
  const files = identities.map((identity, i) => ({ ...identity, ...compareSource(ts, oxc, candidate, identity.path, sorted[i].raw, options) }));
  if (candidate) assert.equal(createHash("sha256").update(readFileSync(candidate)).digest("hex"), executableSha256, "Native executable changed during replay");
  const wanted = candidate ? "exact" : "reference_exact";
  const summary = { files: files.length, exactFiles: 0, zeroExpressionFiles: 0, expressions: 0, named: 0, members: 0,
    computedMembers: 0, staticMembers: 0, staticBlocks: 0, otherMembers: 0, zeroMemberExpressions: 0 };
  if (options.includeMethodAsync) Object.assign(summary, { methods: 0, asyncMethods: 0 });
  for (const file of files) if (file.status === wanted) {
    summary.exactFiles++;
    summary.zeroExpressionFiles += Number(file.expressions.length === 0);
    for (const key of Object.keys(file.census)) summary[key] += file.census[key];
  }
  const expectedCensus = { files: cohort.files, expressions: carriers.expressions, named: carriers.named,
    ...memberExpectations[cohortName],
    ...(options.includeMethodAsync ? methodAsyncExpectations[cohortName] : {}) };
  return {
    schema: 1, projection: options.includeMethodAsync
      ? "javascript-authored-class-expression-async-v1" : "javascript-authored-class-expression-members-v1", cohort: cohortName,
    status: summary.exactFiles === cohort.files
      && Object.entries(expectedCensus).every(([key, count]) => summary[key] === count) ? wanted : "disagreement",
    sourceCommit: cohort.commit, sourceManifestSha256, nativeExecutableSha256: executableSha256,
    frontends: { node: process.version, typescript: ts.version, oxc: "0.95.0", native: candidate ? "0.159.0" : null },
    scope: {
      carriers: "every named and anonymous ClassExpression, including those with no supported members; declaration classes excluded",
      members: "written immediate methods, constructors, getters, setters and fields; source key spelling/range, owner expression start and static/computed flags",
      ...(options.includeMethodAsync ? { methodAsync: "authored async boolean on every ordinary method, including false; absent on constructors, accessors and fields; no generator facet" } : {}),
      excluded: "static blocks retain separate original spans; empty semicolons are syntax separators; other member syntax prevents qualification",
      grammar: ".js/.mjs/.jsx module and .cjs script with existing JSX/contextual admission; no TS/TSX qualification",
      nonclaims: "no inferred names, runtime values, binding resolution, graph admission, declaration grouping or changed existing modes",
    },
    expectedCensus, summary, files,
  };
}

function originalsAt(root) {
  const files = [], pending = [""];
  while (pending.length) {
    const dir = pending.pop();
    for (const entry of readdirSync(join(root, dir), { withFileTypes: true })) {
      const path = dir ? `${dir}/${entry.name}` : entry.name;
      if (entry.isDirectory()) pending.push(path);
      else if (entry.isFile() && javascriptExtensions.has(extname(path))) files.push({ path, raw: readFileSync(join(root, path)) });
    }
  }
  return files;
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const arguments_ = process.argv.slice(2);
  const includeMethodAsync = arguments_[0] === "--async";
  if (includeMethodAsync) arguments_.shift();
  const [typescript, oxc, candidate, cohort, root, output, ...extra] = arguments_;
  assert.ok(typescript && oxc && candidate && cohort && root && output && !extra.length,
    "Usage: node compare_javascript_class_expression_members.mjs [--async] TYPESCRIPT_DIR OXC_DIR PROBE_OR_DASH COHORT SOURCE_ROOT OUTPUT_JSON_OR_DASH");
  assert.equal(process.version, "v24.18.0");
  const report = compareOriginals(loadTypeScript(typescript), await loadOxc(oxc), candidate === "-" ? null : candidate, cohort, originalsAt(root), { includeMethodAsync });
  if (output === "-") console.log(JSON.stringify(report));
  else { writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n"); console.log(JSON.stringify(report.summary)); }
  if (report.status !== (candidate === "-" ? "reference_exact" : "exact")) process.exitCode = 1;
}
