// Independent Oxc lexical evidence for alias-owned generic parameter references.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { isDeepStrictEqual } from "node:util";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { byteOffsets } from "./compare_javascript_commonjs_requires.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import { projectOxcAliasReferences, sourceFiles } from "./compare_typescript_alias_references.mjs";

const genericScopes = new Set([
  "TSFunctionType", "TSConstructorType", "TSMethodSignature",
  "TSCallSignatureDeclaration", "TSConstructSignatureDeclaration",
]);
const expressionScopes = new Set([
  "FunctionExpression", "ArrowFunctionExpression", "FunctionDeclaration",
  "ClassExpression", "ClassDeclaration", "BlockStatement", "TSModuleDeclaration",
  "TSTypeAliasDeclaration", "TSInterfaceDeclaration",
]);

function children(node) {
  return Object.values(node).flatMap((value) => Array.isArray(value)
    ? value.filter((child) => typeof child?.type === "string")
    : typeof value?.type === "string" ? [value] : []);
}

function shadow(scope, names) {
  const nested = new Map(scope);
  for (const name of names) nested.set(name, null);
  return nested;
}

function inferredNames(extendsType) {
  const names = [];
  const pending = [extendsType];
  while (pending.length) {
    const node = pending.pop();
    // Only the nested extends operand belongs to that conditional's inference
    // scope. Its check and both branches still belong to the surrounding extends.
    if (node.type === "TSConditionalType") {
      pending.push(node.checkType, node.trueType, node.falseType);
      continue;
    }
    if (node.type === "TSInferType") names.push(node.typeParameter.name.name);
    pending.push(...children(node));
  }
  return names;
}

/** Extract from Oxc and original bytes only; this function never receives an oracle. */
export function projectOxcAliasParameters(oxc, filename, raw) {
  const written = projectOxcAliasReferences(oxc, filename, raw);
  if (written.status !== "accepted" || !written.references.length) return written;
  const source = raw.toString("utf8");
  const parsed = oxc.parseSync(filename, source, { astType: "ts" });
  assert.equal(parsed.errors.length, 0, "The written-inventory parser already admitted these bytes");
  const aliases = [];
  const pending = [parsed.program];
  while (pending.length) {
    const node = pending.pop();
    if (node.type === "TSTypeAliasDeclaration") aliases.push(node);
    pending.push(...children(node));
  }
  const observations = new Map();
  const positions = new Set();
  for (const alias of aliases) {
    const scope = new Map();
    for (const parameter of alias.typeParameters?.params ?? []) {
      const declarations = scope.get(parameter.name.name) ?? [];
      declarations.push({ parameter, aliasOwner: alias.id.start });
      scope.set(parameter.name.name, declarations);
    }
    const work = [{ node: alias.typeAnnotation, scope }];
    while (work.length) {
      const { node, scope: inherited } = work.pop();
      let scope = inherited;
      if (expressionScopes.has(node.type) || (node.typeParameters && !genericScopes.has(node.type))) {
        return { status: "unsupported_scope", diagnostics: [{ kind: node.type, start: Buffer.byteLength(source.slice(0, node.start)) }], references: [] };
      }
      if (node.type === "TSConditionalType") {
        work.push(
          { node: node.checkType, scope }, { node: node.extendsType, scope },
          { node: node.trueType, scope: shadow(scope, inferredNames(node.extendsType)) },
          { node: node.falseType, scope },
        );
        continue;
      }
      if (node.type === "TSMappedType") scope = shadow(scope, [node.key.name]);
      if (node.type === "TSInferType") scope = shadow(scope, [node.typeParameter.name.name]);
      if (node.typeParameters) scope = shadow(scope, node.typeParameters.params.map(({ name }) => name.name));
      if (node.type === "TSTypeReference") {
        // Qualified roots are namespace lookups. An alias's type parameter does
        // not bind T in T.Member, even when a same-named namespace also exists.
        const declarations = node.typeName.type === "Identifier" ? scope.get(node.typeName.name) : null;
        const key = `${alias.id.start}:${node.start}`;
        assert.ok(!observations.has(key), "Each written reference must be visited once");
        observations.set(key, declarations ?? null);
        positions.add(alias.id.start);
        positions.add(node.start);
        for (const { parameter, aliasOwner } of declarations ?? []) {
          for (const at of [parameter.start, parameter.end, parameter.name.start, parameter.name.end, aliasOwner]) positions.add(at);
        }
      }
      work.push(...children(node).map((child) => ({ node: child, scope })));
    }
  }
  const bytes = byteOffsets(source, [...positions]);
  const byAnchor = new Map([...observations].map(([key, declarations]) => {
    const [owner, start] = key.split(":").map(Number);
    return [`${bytes.get(owner)}:${bytes.get(start)}`, declarations];
  }));
  assert.equal(byAnchor.size, written.references.length, "Candidate scope walk must preserve the entire written inventory");
  const declaration = ({ parameter, aliasOwner }) => ({
    kind: "TypeParameter", start: bytes.get(parameter.start), end: bytes.get(parameter.end),
    name: { start: bytes.get(parameter.name.start), end: bytes.get(parameter.name.end), text: source.slice(parameter.name.start, parameter.name.end) },
    aliasOwner: bytes.get(aliasOwner),
  });
  return { ...written, references: written.references.map((reference) => {
    const key = `${reference.owner}:${reference.start}`;
    assert.ok(byAnchor.has(key), "Candidate is missing a written reference anchor");
    const declarations = byAnchor.get(key);
    const rootBinding = {
      ...reference.name.parts[0], outcome: declarations ? "alias_type_parameter" : "other_binding",
      ...(declarations ? { declarations: declarations.map(declaration) } : {}),
    };
    return { ...reference, rootBinding };
  }) };
}

/** Compare one narrow binding projection; preserve all other compiler facts separately. */
export function compareAliasParameterCorpus(oxc, root, pin, oracle) {
  assert.equal(oracle.schema, 1);
  assert.equal(oracle.projection, "typescript-alias-compiler-bindings");
  assert.equal(oracle.oracle.typescript, "5.9.3");
  assert.equal(oracle.oracle.node, "v24.18.0");
  assert.equal(oracle.sourceManifestSha256, pin);
  assert.ok(["positive_references", "zero_references"].includes(oracle.expectation));
  const paths = sourceFiles(root);
  assert.ok(paths.length, "No original files in the supplied root");
  assert.deepEqual(paths, oracle.files.map(({ source }) => source), "Compiler source inventory differs");
  assert.equal(paths.length, oracle.summary.files);
  assert.equal(oracle.summary.observedFiles, paths.length);
  const inventory = createHash("sha256");
  const summary = {
    files: paths.length, exactFiles: 0, references: 0, roots: 0, aliasParameters: 0,
    otherBindings: 0, disagreements: 0, otherRootOutcomes: {},
  };
  const files = paths.map((source, index) => {
    const raw = readFileSync(join(root, source));
    const sha256 = createHash("sha256").update(raw).digest("hex");
    inventory.update(`${JSON.stringify(source)}\t${sha256}\n`);
    const expected = oracle.files[index];
    assert.equal(expected.status, "observed");
    assert.equal(sha256, expected.sha256, `${source}: compiler original bytes differ`);
    assert.equal(raw.length, expected.bytes, `${source}: compiler byte count differs`);
    const candidate = projectOxcAliasParameters(oxc, source, raw);
    if (candidate.status !== "accepted") {
      summary.disagreements++;
      return { source, bytes: raw.length, sha256, disagreement: { candidate } };
    }
    assert.deepEqual({ aliases: candidate.aliases, excluded: candidate.excluded },
      { aliases: expected.aliases, excluded: expected.excluded }, `${source}: written aliases differ`);
    assert.deepEqual(candidate.references.map(({ rootBinding: _root, ...written }) => written),
      expected.references.map(({ bindings: _bindings, ...written }) => written), `${source}: written references differ`);
    const references = candidate.references.map(({ rootBinding, ...written }, index) => {
      const bindings = expected.references[index].bindings;
      assert.deepEqual(bindings.map(({ start, end, text }) => ({ start, end, text })), written.name.parts,
        `${source}: compiler segment anchors differ`);
      const first = bindings[0];
      assert.ok(["alias_type_parameter", "in_file_declaration", "source_import_binding", "unavailable"].includes(first.outcome));
      const projected = first.outcome === "alias_type_parameter" ? first
        : { ...written.name.parts[0], outcome: "other_binding" };
      summary.references++;
      summary.roots++;
      if (first.outcome === "alias_type_parameter") summary.aliasParameters++;
      else {
        summary.otherBindings++;
        summary.otherRootOutcomes[first.outcome] = (summary.otherRootOutcomes[first.outcome] ?? 0) + 1;
      }
      const disagreement = !isDeepStrictEqual(rootBinding, projected);
      if (disagreement) summary.disagreements++;
      return { ...written, rootBinding, compilerBindings: bindings, ...(disagreement ? { expectedRootBinding: projected } : {}) };
    });
    if (!references.some((reference) => reference.expectedRootBinding)) summary.exactFiles++;
    return { source, bytes: raw.length, sha256, references };
  });
  assert.equal(inventory.digest("hex"), pin, "Original source inventory differs from its registered digest");
  // A refused file is a failed comparison, never a smaller successful denominator.
  if (summary.exactFiles === summary.files) {
    assert.equal(summary.references, oracle.summary.references, "Compiler reference denominator differs");
    assert.equal(summary.references === 0, oracle.expectation === "zero_references");
  }
  return {
    schema: 1, projection: "typescript-alias-parameter-roots", sourceManifestSha256: pin,
    expectation: oracle.expectation, oracle: { ...oracle.oracle },
    candidate: { name: "oxc-parser", version: "0.95.0", astType: "ts" },
    scope: {
      denominator: "Every authored alias RHS reference and its first written name segment",
      binding: "Alias-owned generic parameter declarations at standalone type names, respecting type-local shadowing",
      others: "other_binding excludes only alias type parameters; compilerBindings preserves the original other observations",
      admission: "Written alias syntax admission; expression scopes inside alias RHS need separate lexical qualification",
      limits: "No non-parameter binding, imported target, project resolution, semantic validity or public graph claim",
    },
    summary, files,
  };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [oxcPath, root, pin, oraclePath, output, ...extra] = process.argv.slice(2);
  assert.ok(oxcPath && root && /^[a-f0-9]{64}$/u.test(pin) && oraclePath && output && !extra.length,
    "Usage: node compare_typescript_alias_parameters.mjs OXC_DIR SOURCE_ROOT SHA256 BINDING_ORACLE_JSON OUTPUT_JSON");
  assert.equal(process.version, "v24.18.0", "Use the pinned oracle runtime");
  const oracleBytes = readFileSync(oraclePath);
  const report = compareAliasParameterCorpus(await loadOxc(oxcPath), root, pin, JSON.parse(oracleBytes));
  report.oracleSha256 = createHash("sha256").update(oracleBytes).digest("hex");
  writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n");
  console.log(JSON.stringify(report.summary, null, 2));
  if (report.summary.disagreements) process.exitCode = 1;
}
