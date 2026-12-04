// Source-only declaration identity, with eligibility checked before compiler symbols.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { isDeepStrictEqual } from "node:util";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { byteOffsets } from "./compare_javascript_commonjs_requires.mjs";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import { projectOxcAliasReferences, projectTypeScriptAliasReferences, sourceFiles } from "./compare_typescript_alias_references.mjs";

const oxcKinds = new Map([
  ["ClassDeclaration", "class"], ["TSInterfaceDeclaration", "interface"],
  ["TSTypeAliasDeclaration", "type_alias"], ["TSEnumDeclaration", "enum"],
]);
const compilerKinds = new Map([
  ["ClassDeclaration", "class"], ["InterfaceDeclaration", "interface"],
  ["TypeAliasDeclaration", "type_alias"], ["EnumDeclaration", "enum"],
]);
const oxcTypeScopes = new Set([
  "TSConditionalType", "TSMappedType", "TSInferType", "TSFunctionType", "TSConstructorType",
  "TSMethodSignature", "TSCallSignatureDeclaration", "TSConstructSignatureDeclaration", "TSIndexSignature",
]);
const oxcExpressionScopes = new Set([
  "FunctionExpression", "ArrowFunctionExpression", "FunctionDeclaration", "ClassDeclaration",
  "ClassExpression", "BlockStatement", "TSModuleDeclaration", "TSInterfaceDeclaration",
]);
const excluded = (reason) => ({ outcome: "excluded", reason });

// This helper converts positions only. The two frontends collect names, scopes,
// declarations and eligibility independently; the checker is never an input here.
function materializer(source, entries, positions) {
  for (const entry of entries) {
    positions.add(entry.nameStart);
    if (entry.target) for (const at of [entry.target.start, entry.target.end, entry.target.name.start, entry.target.name.end]) positions.add(at);
  }
  const bytes = byteOffsets(source, [...positions]);
  const target = (item) => ({
    kind: item.kind, start: bytes.get(item.start), end: bytes.get(item.end),
    name: { start: bytes.get(item.name.start), end: bytes.get(item.name.end), text: source.slice(item.name.start, item.name.end) },
  });
  return {
    bytes, target,
    entries: entries.map((entry) => ({ ...entry, nameStart: bytes.get(entry.nameStart), ...(entry.target ? { target: target(entry.target) } : {}) })),
  };
}

/** Candidate: Oxc and original bytes only, including the exclusion decisions. */
export function projectOxcDirectTypeTargets(oxc, filename, raw) {
  const written = projectOxcAliasReferences(oxc, filename, raw);
  if (written.status !== "accepted") return written;
  const source = raw.toString("utf8");
  const parsed = oxc.parseSync(filename, source, { astType: "ts" });
  assert.equal(parsed.errors.length, 0);
  const entries = [];
  const directAliases = new Set();
  const problems = new Set();
  const add = (id, category, target) => {
    if (id?.type === "Identifier") entries.push({ name: id.name, nameStart: id.start, category, ...(target ? { target } : {}) });
  };
  const pattern = (node) => {
    if (!node) return;
    if (node.type === "Identifier") add(node, "value");
    else if (node.type === "ArrayPattern") node.elements.forEach(pattern);
    else if (node.type === "ObjectPattern") node.properties.forEach((property) => pattern(property.type === "RestElement" ? property.argument : property.value));
    else if (node.type === "AssignmentPattern") pattern(node.left);
    else if (node.type === "RestElement") pattern(node.argument);
    else problems.add("unsupported_source_binding");
  };
  for (const statement of parsed.program.body) {
    const exported = statement.type === "ExportNamedDeclaration" || statement.type === "ExportDefaultDeclaration";
    const node = exported ? statement.declaration : statement;
    if (!node) continue;
    const kind = oxcKinds.get(node.type);
    if (kind) {
      if (node.type === "TSTypeAliasDeclaration") directAliases.add(node.id.start);
      // Oxc's export wrapper can start after decorators written before `export`.
      // They are still part of the authored declaration retained by the compiler.
      const start = Math.min(statement.start, node.start, ...(node.decorators ?? []).map((decorator) => decorator.start));
      add(node.id, kind, { kind, start, end: statement.end, name: node.id });
    } else if (node.type === "VariableDeclaration") node.declarations.forEach(({ id }) => pattern(id));
    else if (node.type === "FunctionDeclaration" || node.type === "TSDeclareFunction") add(node.id, "value");
    else if (node.type === "ImportDeclaration") node.specifiers.forEach(({ local }) => add(local, "import"));
    else if (node.type === "TSImportEqualsDeclaration") add(node.id, "import");
    else if (node.type === "TSModuleDeclaration") add(node.id, "namespace");
    else if (node.type === "TSNamespaceExportDeclaration") problems.add("namespace_export");
    else if (!exported && !["ExportAllDeclaration", "TSExportAssignment", "ExpressionStatement", "EmptyStatement", "DebuggerStatement"].includes(node.type)) {
      // A block or control-flow statement can contribute hoisted source bindings.
      // This first direct-declaration proof does not infer their effects.
      problems.add("nonflat_source_statements");
    }
  }
  const contexts = new Map();
  const positions = new Set();
  const pending = [{ node: parsed.program, owner: null, typeScope: false, expressionScope: false }];
  while (pending.length) {
    const state = pending.pop();
    const { node, owner } = state;
    if (node.type === "TSModuleDeclaration" && node.global) problems.add("global_augmentation");
    const alias = node.type === "TSTypeAliasDeclaration";
    const typeScope = state.typeScope || oxcTypeScopes.has(node.type);
    const expressionScope = state.expressionScope || oxcExpressionScopes.has(node.type);
    if (owner && node.type === "TSTypeReference") {
      positions.add(node.start);
      contexts.set(node.start, { owner, name: node.typeName.type === "Identifier" ? node.typeName.name : null, typeScope, expressionScope });
    }
    for (const [key, value] of Object.entries(node)) {
      const childOwner = alias ? (key === "typeAnnotation" ? node : null) : owner;
      const childState = { owner: childOwner, typeScope: alias ? false : typeScope, expressionScope: alias ? false : expressionScope };
      for (const child of Array.isArray(value) ? value : [value]) {
        if (typeof child?.type === "string") pending.push({ node: child, ...childState });
      }
    }
  }
  entries.sort((left, right) => left.nameStart - right.nameStart);
  const converted = materializer(source, entries, positions);
  const names = new Map();
  for (const entry of converted.entries) {
    const matches = names.get(entry.name) ?? [];
    matches.push(entry);
    names.set(entry.name, matches);
  }
  const byStart = new Map([...contexts].map(([at, context]) => [converted.bytes.get(at), context]));
  const scopeProblems = [...problems].sort();
  const references = written.references.map((reference) => {
    const context = byStart.get(reference.start);
    assert.ok(context, "Missing Oxc context for a written reference");
    let directTarget;
    if (context.name === null) directTarget = excluded("qualified_reference");
    else if (!directAliases.has(context.owner.id.start)) directTarget = excluded("non_direct_alias");
    else if (scopeProblems.length) directTarget = excluded("source_scope_unqualified");
    else if (context.typeScope) directTarget = excluded("type_local_scope");
    else if (context.expressionScope) directTarget = excluded("expression_scope");
    else if ((context.owner.typeParameters?.params ?? []).some(({ name }) => name.name === context.name)) directTarget = excluded("alias_parameter");
    else {
      const matches = names.get(context.name) ?? [];
      if (matches.length > 1) directTarget = excluded("multiple_source_bindings");
      else if (!matches[0]?.target) directTarget = excluded(matches[0]?.category === "import" ? "source_import" : "no_direct_type_declaration");
      else directTarget = { outcome: "linked", target: matches[0].target };
    }
    return { ...reference, directTarget };
  });
  return { ...written, sourceBindings: converted.entries, scopeProblems, references };
}

/** Independent TypeScript AST eligibility, without consulting a TypeChecker. */
export function projectTypeScriptDirectTypeTargets(ts, filename, raw) {
  const written = projectTypeScriptAliasReferences(ts, filename, raw);
  if (written.status !== "accepted") return written;
  const source = raw.toString("utf8");
  const tree = ts.createSourceFile(filename, source, ts.ScriptTarget.Latest, true);
  const entries = [];
  const problems = new Set();
  const add = (name, category, target) => {
    if (name && ts.isIdentifier(name)) entries.push({ name: name.text, nameStart: name.getStart(tree), category, ...(target ? { target } : {}) });
  };
  const bindingName = (name) => {
    if (ts.isIdentifier(name)) add(name, "value");
    else if (ts.isObjectBindingPattern(name) || ts.isArrayBindingPattern(name)) {
      for (const element of name.elements) if (ts.isBindingElement(element)) bindingName(element.name);
    } else problems.add("unsupported_source_binding");
  };
  for (const node of tree.statements) {
    const kind = compilerKinds.get(ts.SyntaxKind[node.kind]);
    if (kind) add(node.name, kind, { kind, start: node.getStart(tree), end: node.end, name: node.name && { start: node.name.getStart(tree), end: node.name.end } });
    else if (ts.isVariableStatement(node)) node.declarationList.declarations.forEach(({ name }) => bindingName(name));
    else if (ts.isFunctionDeclaration(node)) add(node.name, "value");
    else if (ts.isImportDeclaration(node)) {
      add(node.importClause?.name, "import");
      const named = node.importClause?.namedBindings;
      if (named && ts.isNamespaceImport(named)) add(named.name, "import");
      else if (named) named.elements.forEach(({ name }) => add(name, "import"));
    } else if (ts.isImportEqualsDeclaration(node)) add(node.name, "import");
    else if (ts.isModuleDeclaration(node)) add(node.name, "namespace");
    else if (ts.isNamespaceExportDeclaration(node)) problems.add("namespace_export");
    else if (!ts.isExportDeclaration(node) && !ts.isExportAssignment(node) && !ts.isExpressionStatement(node)
      && node.kind !== ts.SyntaxKind.EmptyStatement && node.kind !== ts.SyntaxKind.DebuggerStatement) problems.add("nonflat_source_statements");
  }
  const references = new Map();
  const positions = new Set();
  const visit = (node) => {
    if (ts.isModuleDeclaration(node) && (node.flags & ts.NodeFlags.GlobalAugmentation)) problems.add("global_augmentation");
    if (ts.isTypeReferenceNode(node)) {
      const at = node.getStart(tree);
      positions.add(at);
      references.set(at, node);
    }
    ts.forEachChild(node, visit);
  };
  visit(tree);
  entries.sort((left, right) => left.nameStart - right.nameStart);
  const converted = materializer(source, entries, positions);
  const byStart = new Map([...references].map(([at, node]) => [converted.bytes.get(at), node]));
  const scopeProblems = [...problems].sort();
  const typeScopes = new Set([
    ts.SyntaxKind.ConditionalType, ts.SyntaxKind.MappedType, ts.SyntaxKind.InferType,
    ts.SyntaxKind.FunctionType, ts.SyntaxKind.ConstructorType, ts.SyntaxKind.MethodSignature,
    ts.SyntaxKind.CallSignature, ts.SyntaxKind.ConstructSignature, ts.SyntaxKind.IndexSignature,
  ]);
  return { ...written, sourceBindings: converted.entries, scopeProblems, references: written.references.map((reference) => {
    const node = byStart.get(reference.start);
    assert.ok(node, "Missing TypeScript context for a written reference");
    let owner = node.parent;
    let typeScope = false;
    let expressionScope = false;
    while (owner && !ts.isTypeAliasDeclaration(owner)) {
      typeScope ||= typeScopes.has(owner.kind)
        || ((ts.isGetAccessorDeclaration(owner) || ts.isSetAccessorDeclaration(owner))
          && (ts.isTypeLiteralNode(owner.parent) || ts.isInterfaceDeclaration(owner.parent)));
      expressionScope ||= ts.isFunctionLike(owner) || ts.isClassLike(owner) || ts.isBlock(owner)
        || ts.isModuleDeclaration(owner) || ts.isInterfaceDeclaration(owner);
      owner = owner.parent;
    }
    assert.ok(owner);
    let directTarget;
    if (!ts.isIdentifier(node.typeName)) directTarget = excluded("qualified_reference");
    else if (owner.parent !== tree) directTarget = excluded("non_direct_alias");
    else if (scopeProblems.length) directTarget = excluded("source_scope_unqualified");
    else if (typeScope) directTarget = excluded("type_local_scope");
    else if (expressionScope) directTarget = excluded("expression_scope");
    else if (owner.typeParameters?.some(({ name }) => name.text === node.typeName.text)) directTarget = excluded("alias_parameter");
    else {
      const declarations = converted.entries.filter(({ name }) => name === node.typeName.text);
      if (declarations.length > 1) directTarget = excluded("multiple_source_bindings");
      else if (declarations.length === 1 && declarations[0].target) directTarget = { outcome: "linked", target: declarations[0].target };
      else directTarget = excluded(declarations[0]?.category === "import" ? "source_import" : "no_direct_type_declaration");
    }
    return { ...reference, directTarget };
  }) };
}

export function compareDirectTypeTargetCorpus(ts, oxc, root, pin, oracle) {
  assert.equal(oracle.schema, 1);
  assert.equal(oracle.projection, "typescript-alias-compiler-bindings");
  assert.equal(oracle.oracle.typescript, ts.version);
  assert.equal(oracle.oracle.node, "v24.18.0");
  assert.equal(oracle.sourceManifestSha256, pin);
  assert.ok(["positive_references", "zero_references"].includes(oracle.expectation));
  const paths = sourceFiles(root);
  assert.ok(paths.length);
  assert.deepEqual(paths, oracle.files.map(({ source }) => source), "Compiler source inventory differs");
  assert.equal(paths.length, oracle.summary.files);
  assert.equal(paths.length, oracle.summary.observedFiles);
  const inventory = createHash("sha256");
  const summary = { files: paths.length, exactFiles: 0, references: 0, linked: 0, excluded: 0, disagreements: 0, byTargetKind: {}, exclusions: {} };
  const files = paths.map((source, index) => {
    const raw = readFileSync(join(root, source));
    const sha256 = createHash("sha256").update(raw).digest("hex");
    inventory.update(`${JSON.stringify(source)}\t${sha256}\n`);
    const expected = oracle.files[index];
    assert.equal(expected.status, "observed");
    assert.equal(sha256, expected.sha256, `${source}: original bytes differ`);
    assert.equal(raw.length, expected.bytes);
    const reference = projectTypeScriptDirectTypeTargets(ts, source, raw);
    const candidate = projectOxcDirectTypeTargets(oxc, source, raw);
    assert.equal(reference.status, "accepted", source);
    assert.equal(candidate.status, "accepted", source);
    const strip = ({ directTarget: _target, ...written }) => written;
    const written = expected.references.map(({ bindings: _bindings, ...record }) => record);
    assert.deepEqual(reference.references.map(strip), written, `${source}: TypeScript written inventory differs`);
    assert.deepEqual(candidate.references.map(strip), written, `${source}: Oxc written inventory differs`);
    assert.deepEqual({ aliases: candidate.aliases, excluded: candidate.excluded }, { aliases: expected.aliases, excluded: expected.excluded });
    const fileDisagreements = summary.disagreements;
    const structuralDisagreement = !isDeepStrictEqual(candidate.sourceBindings, reference.sourceBindings)
      || !isDeepStrictEqual(candidate.scopeProblems, reference.scopeProblems);
    if (structuralDisagreement) summary.disagreements++;
    const references = candidate.references.map(({ directTarget, ...written }, index) => {
      const expectedTarget = reference.references[index].directTarget;
      const bindings = expected.references[index].bindings;
      assert.deepEqual(bindings.map(({ start, end, text }) => ({ start, end, text })), written.name.parts);
      let compilerAgreement = true;
      if (expectedTarget.outcome === "linked") {
        const binding = bindings[0];
        const declaration = binding.declarations?.[0];
        compilerAgreement = binding.outcome === "in_file_declaration" && binding.declarations.length === 1
          && isDeepStrictEqual(expectedTarget.target, declaration && { ...declaration, kind: compilerKinds.get(declaration.kind) });
        summary.linked++;
        summary.byTargetKind[expectedTarget.target.kind] = (summary.byTargetKind[expectedTarget.target.kind] ?? 0) + 1;
      } else {
        summary.excluded++;
        summary.exclusions[expectedTarget.reason] = (summary.exclusions[expectedTarget.reason] ?? 0) + 1;
      }
      summary.references++;
      const disagreement = !isDeepStrictEqual(directTarget, expectedTarget) || !compilerAgreement;
      if (disagreement) summary.disagreements++;
      return { ...written, directTarget, compilerBindings: bindings, ...(disagreement ? { disagreement: { expectedTarget, compilerAgreement } } : {}) };
    });
    if (summary.disagreements === fileDisagreements) summary.exactFiles++;
    return { source, bytes: raw.length, sha256, sourceBindings: candidate.sourceBindings, scopeProblems: candidate.scopeProblems, references,
      ...(structuralDisagreement ? { structuralDisagreement: { sourceBindings: reference.sourceBindings, scopeProblems: reference.scopeProblems } } : {}) };
  });
  assert.equal(inventory.digest("hex"), pin);
  assert.equal(summary.references, oracle.summary.references, "Complete compiler denominator differs");
  assert.equal(summary.references === 0, oracle.expectation === "zero_references");
  return {
    schema: 1, projection: "typescript-direct-type-declaration-targets", sourceManifestSha256: pin,
    expectation: oracle.expectation, oracle: { typescript: ts.version, node: process.version },
    candidate: { name: "oxc-parser", version: "0.95.0", astType: "ts" },
    scope: {
      denominator: "Every authored alias RHS reference in the exact compiler receipt",
      eligibility: "Direct source aliases, unqualified names, independently matched authored scope and unique direct class/interface/type_alias/enum bindings",
      identity: "Same-source declaration kind, full declaration span and written name byte anchor, including forward targets",
      exclusions: "Qualified and local aliases, type-local or expression scopes, alias parameters, imports, duplicate/merged names, global augmentations and non-flat source bindings",
      limits: "Excluded rows retain compiler evidence; no target claim for them, no project/runtime resolution or public graph admission",
    }, summary, files,
  };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [typescript, oxcPath, root, pin, oraclePath, output, ...extra] = process.argv.slice(2);
  assert.ok(typescript && oxcPath && root && /^[a-f0-9]{64}$/u.test(pin) && oraclePath && output && !extra.length,
    "Usage: node compare_typescript_direct_type_targets.mjs TYPESCRIPT_DIR OXC_DIR SOURCE_ROOT SHA256 BINDING_ORACLE_JSON OUTPUT_JSON");
  assert.equal(process.version, "v24.18.0");
  const bytes = readFileSync(oraclePath);
  const report = compareDirectTypeTargetCorpus(loadTypeScript(typescript), await loadOxc(oxcPath), root, pin, JSON.parse(bytes));
  report.oracleSha256 = createHash("sha256").update(bytes).digest("hex");
  writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n");
  console.log(JSON.stringify(report.summary, null, 2));
  if (report.summary.disagreements) process.exitCode = 1;
}
