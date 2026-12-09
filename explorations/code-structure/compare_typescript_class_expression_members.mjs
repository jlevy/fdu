// Three independently extracted whole-source class-expression member projections.
import assert from "node:assert/strict";
import { isUtf8 } from "node:buffer";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync, readdirSync } from "node:fs";
import { extname, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import { materializeExpressionMembers } from "./collect_javascript_class_expression_members_oracle.mjs";
import { classifyNativeRun, compareProjections } from "./compare_javascript_class_expression_members.mjs";
import { acceptsClassExpressionSource, classExpressionProfile, plainTypeScriptExtensions, projectTypeScriptClassExpressionMembers } from "./collect_typescript_class_expression_members_oracle.mjs";

export function projectOxcTypeScriptClassExpressionMembers(oxc, filename, raw, { selector = "plain" } = {}) {
  if (!acceptsClassExpressionSource(filename, selector)) return { status: "source_refused", reason: "source is outside the selected TypeScript dialect" };
  if (!isUtf8(raw)) return { status: "source_refused", reason: "invalid UTF-8" };
  const source = raw.toString("utf8");
  // Independent grammar witness, without Oxc's checker-like semantic pass.
  // Admission disagreements against the normative compiler profile remain failures.
  let parsed, program, errors;
  const failed = (stage, error) => ({ status: "frontend_error", stage, name: error.name, message: error.message });
  try { parsed = oxc.parseSync(filename, source, { astType: "ts", showSemanticErrors: false }); }
  catch (error) { return failed("parse", error); }
  // Oxc serializes its AST lazily. Serialization failure is an operational observation,
  // never a syntax refusal, even when a diagnostic was also available.
  try { ({ program, errors } = parsed); }
  catch (error) { return failed("serialize", error); }
  if (errors.length) return { status: "source_refused", diagnostics: errors };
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
        if (member.type === "MethodDefinition" || member.type === "TSAbstractMethodDefinition") {
          kind = { constructor: "constructor", method: "method", get: "getter", set: "setter" }[member.kind];
        } else if (member.type === "PropertyDefinition" || member.type === "AccessorProperty"
          || member.type === "TSAbstractPropertyDefinition" || member.type === "TSAbstractAccessorProperty") kind = "field";
        const key = member.key;
        const supportedKey = key && (member.computed || new Set([
          "Identifier", "PrivateIdentifier", "Literal",
        ]).has(key.type));
        if (!kind || !supportedKey) { expression.otherMembers.push(span(member)); continue; }
        expression.members.push({
          kind, start: key.start, end: key.end, owner: node.start,
          static: member.static, computed: member.computed,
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
  return materializeExpressionMembers(source, expressions);
}

export function projectSource(ts, oxc, candidate, filename, raw, options = {}) {
  const reference = projectTypeScriptClassExpressionMembers(ts, filename, raw, options);
  const second = projectOxcTypeScriptClassExpressionMembers(oxc, filename, raw, options);
  const native = candidate ? classifyNativeRun(spawnSync(candidate, ["--typescript-class-expression-members", "--stdin", filename], {
    input: raw, timeout: 30_000, maxBuffer: 16 * 1024 * 1024,
  })) : undefined;
  return { reference, second, native };
}

export function compareSource(ts, oxc, candidate, filename, raw) {
  const { reference, second, native } = projectSource(ts, oxc, candidate, filename, raw);
  return compareProjections(reference, second, native);
}

const positive = JSON.parse(readFileSync(new URL("./native-frontends/typescript-class-expression-corpus.json", import.meta.url)));
const dialects = JSON.parse(readFileSync(new URL("./native-frontends/dialect-corpora.json", import.meta.url))).cohorts;
const empty = { expressions: 0, named: 0, members: 0, computedMembers: 0, staticMembers: 0, staticBlocks: 0, otherMembers: 0, zeroMemberExpressions: 0 };
export const cohorts = {
  "typescript-class-expressions": { ...positive, expected: { ...empty, files: 15, zeroExpressionFiles: 1,
    expressions: 22, named: 5, members: 19, staticMembers: 11, zeroMemberExpressions: 5 } },
  tbd: { repository: "jlevy/tbd", commit: "0006467fa4533d20aed5640b4cb396cb7d7ff204",
    sourceManifestSha256: "4626011e973024cc561afb05f2d7840682d46cc798e548497366c8f77fe6b6c6",
    expected: { ...empty, files: 391, zeroExpressionFiles: 391 } },
  ...Object.fromEntries(dialects.filter(({ name }) => ["typescript-enums", "vscode-computed-members"].includes(name))
    .map((cohort) => [cohort.name, { ...cohort, expected: { ...empty, files: cohort.files.length, zeroExpressionFiles: cohort.files.length } }])),
};

export function compareOriginals(ts, oxc, candidate, cohortName, originals) {
  const cohort = cohorts[cohortName];
  assert.ok(cohort, "Unknown frozen TypeScript class-expression cohort");
  const sorted = [...originals].sort((a, b) => a.path < b.path ? -1 : a.path > b.path ? 1 : 0);
  assert.equal(new Set(sorted.map(({ path }) => path)).size, sorted.length, "Duplicate source path");
  assert.ok(sorted.every(({ path }) => plainTypeScriptExtensions.has(extname(path))), "No TSX or other dialect may enter this cohort");
  const manifest = createHash("sha256");
  const identities = sorted.map(({ path, raw }) => {
    const sha256 = createHash("sha256").update(raw).digest("hex");
    manifest.update(`${JSON.stringify(path)}\t${sha256}\n`);
    return { path, bytes: raw.length, sha256 };
  });
  const sourceManifestSha256 = manifest.digest("hex");
  assert.equal(sourceManifestSha256, cohort.sourceManifestSha256, "Original source inventory differs");
  const executableSha256 = candidate ? createHash("sha256").update(readFileSync(candidate)).digest("hex") : null;
  const files = identities.map((identity, i) => ({ ...identity, ...compareSource(ts, oxc, candidate, identity.path, sorted[i].raw) }));
  if (candidate) assert.equal(createHash("sha256").update(readFileSync(candidate)).digest("hex"), executableSha256, "Native executable changed during replay");
  const wanted = candidate ? "exact" : "reference_exact";
  const summary = { files: files.length, exactFiles: 0, zeroExpressionFiles: 0, ...empty };
  for (const file of files) if (file.status === wanted) {
    summary.exactFiles++;
    summary.zeroExpressionFiles += Number(file.expressions.length === 0);
    for (const key of Object.keys(file.census)) summary[key] += file.census[key];
  }
  return {
    schema: 1, projection: "typescript-authored-class-expression-members-v1", profile: classExpressionProfile,
    cohort: cohortName, sourceCommit: cohort.commit, sourceManifestSha256, nativeExecutableSha256: executableSha256,
    status: summary.exactFiles === cohort.expected.files
      && Object.entries(cohort.expected).every(([key, count]) => summary[key] === count) ? wanted : "disagreement",
    frontends: { node: process.version, typescript: ts.version, oxc: "0.95.0", native: candidate ? "swc-next-0.7.0" : null },
    scope: {
      carriers: "every named and anonymous ClassExpression, including empty carriers; declaration classes excluded",
      members: "each immediate written constructor, method signature or implementation, getter, setter and field; original key bytes, owner expression start and static/computed flags",
      excluded: "static blocks retain separate spans; other member syntax prevents qualification; empty semicolons are separators",
      grammar: "plain .ts/.mts/.cts under the existing TypeScript compiler syntactic profile; no TSX qualification; native admission disagreements remain visible",
      nonclaims: "no runtime values, inferred names, symbol resolution, overload grouping, parameter-property synthesis, async/generator facet or runtime graph admission",
    },
    expectedCensus: cohort.expected, summary, files,
  };
}

export function originalsAt(root, extensions = plainTypeScriptExtensions) {
  const files = [], pending = [""];
  while (pending.length) {
    const dir = pending.pop();
    for (const entry of readdirSync(join(root, dir), { withFileTypes: true })) {
      const path = dir ? `${dir}/${entry.name}` : entry.name;
      if (entry.isDirectory()) pending.push(path);
      else if (entry.isFile() && extensions.has(extname(path))) files.push({ path, raw: readFileSync(join(root, path)) });
    }
  }
  return files;
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [typescript, oxc, candidate, cohort, root, output, ...extra] = process.argv.slice(2);
  assert.ok(typescript && oxc && candidate && cohort && root && output && !extra.length,
    "Usage: node compare_typescript_class_expression_members.mjs TYPESCRIPT_DIR OXC_DIR PROBE_OR_DASH COHORT SOURCE_ROOT OUTPUT_JSON_OR_DASH");
  assert.equal(process.version, "v24.18.0");
  const report = compareOriginals(loadTypeScript(typescript), await loadOxc(oxc), candidate === "-" ? null : candidate, cohort, originalsAt(root));
  if (output === "-") console.log(JSON.stringify(report));
  else { writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n"); console.log(JSON.stringify(report.summary)); }
  if (report.status !== (candidate === "-" ? "reference_exact" : "exact")) process.exitCode = 1;
}
