// Join authored alias uses to direct exported types within the pinned source inventory.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { join, posix, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { isDeepStrictEqual } from "node:util";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";
import { sourceFiles } from "./compare_typescript_alias_references.mjs";
import { projectOxcDirectTypeTargets, projectTypeScriptDirectTypeTargets } from "./compare_typescript_direct_type_targets.mjs";
import { sourceInventory, resolveInventoryTarget, resolveCompilerTarget } from "./compare_typescript_relative_targets.mjs";

const virtualRoot = "/source-inventory";
const kinds = new Map([["ClassDeclaration", "class"], ["InterfaceDeclaration", "interface"],
  ["TypeAliasDeclaration", "type_alias"], ["EnumDeclaration", "enum"]]);
const oxcKinds = new Set(["ClassDeclaration", "TSInterfaceDeclaration", "TSTypeAliasDeclaration", "TSEnumDeclaration"]);
const excluded = (reason, binding) => ({ outcome: "excluded", reason, ...(binding ? { binding } : {}) });

// Shared materialization converts positions only, not names, scopes or binding choices.
function anchors(source) {
  const ascii = Buffer.byteLength(source) === source.length;
  const offsets = new Map();
  const byte = (at) => {
    assert.ok(at >= 0 && at <= source.length);
    if (ascii) return at;
    if (!offsets.has(at)) offsets.set(at, Buffer.byteLength(source.slice(0, at)));
    return offsets.get(at);
  };
  const span = (start, end) => ({ start: byte(start), end: byte(end) });
  return { byte, span, text: (start, end) => ({ ...span(start, end), text: source.slice(start, end) }) };
}

function oxcView(oxc, filename, raw) {
  const projection = projectOxcDirectTypeTargets(oxc, filename, raw);
  assert.equal(projection.status, "accepted", `${filename}: Oxc source admission failed`);
  const source = raw.toString("utf8");
  const parsed = oxc.parseSync(filename, source, { astType: "ts" });
  assert.equal(parsed.errors.length, 0);
  const at = anchors(source);
  const text = (node) => at.text(node.start, node.end);
  const imports = new Map();
  const exports = new Map();
  let exportAssignment = false;
  const addExport = (name, declarationName) => exports.set(name, [...(exports.get(name) ?? []), { name, declarationName }]);
  for (const node of parsed.program.body) {
    if (node.type === "ImportDeclaration") {
      for (const specifier of node.specifiers) {
        if (specifier.type !== "ImportSpecifier") continue;
        imports.set(specifier.local.name, {
          importedName: specifier.imported.name ?? specifier.imported.value,
          specifier: node.source.value,
          binding: { kind: "ImportSpecifier", ...at.span(specifier.start, specifier.end), name: text(specifier.local),
            import: { kind: "named", module: { ...text(node.source), kind: "external" },
              typeOnly: node.importKind === "type" || specifier.importKind === "type", imported: text(specifier.imported) } },
        });
      }
    } else if (node.type === "ExportNamedDeclaration") {
      if (oxcKinds.has(node.declaration?.type)) addExport(node.declaration.id.name, node.declaration.id.name);
      for (const specifier of node.specifiers) addExport(specifier.exported.name ?? specifier.exported.value);
    } else if (node.type === "ExportAllDeclaration" && node.exported) addExport(node.exported.name ?? node.exported.value);
    else if (node.type === "TSExportAssignment") exportAssignment = true;
  }
  const names = new Map();
  const moduleDeclarations = [];
  const pending = [parsed.program];
  while (pending.length) {
    const node = pending.pop();
    if (node.type === "TSTypeReference" && node.typeName.type === "Identifier") names.set(at.byte(node.start), node.typeName.name);
    if (node.type === "TSModuleDeclaration" && node.id.type === "Literal" && typeof node.id.value === "string") moduleDeclarations.push(node.id.value);
    for (const value of Object.values(node)) for (const child of Array.isArray(value) ? value : [value]) {
      if (typeof child?.type === "string") pending.push(child);
    }
  }
  return { projection, imports, exports, exportAssignment, names, moduleDeclarations };
}

function typeScriptView(ts, filename, raw) {
  const projection = projectTypeScriptDirectTypeTargets(ts, filename, raw);
  assert.equal(projection.status, "accepted", `${filename}: TypeScript source admission failed`);
  const source = raw.toString("utf8");
  const tree = ts.createSourceFile(filename, source, ts.ScriptTarget.Latest, true);
  const at = anchors(source);
  const text = (node) => at.text(node.getStart(tree), node.end);
  const imports = [];
  const exports = [];
  let exportAssignment = false;
  for (const node of tree.statements) {
    if (ts.isImportDeclaration(node) && node.importClause?.namedBindings && ts.isNamedImports(node.importClause.namedBindings)) {
      for (const specifier of node.importClause.namedBindings.elements) imports.push({
        localName: specifier.name.text, importedName: (specifier.propertyName ?? specifier.name).text,
        specifier: node.moduleSpecifier.text,
        binding: { kind: "ImportSpecifier", ...at.span(specifier.getStart(tree), specifier.end), name: text(specifier.name),
          import: { kind: "named", module: { ...text(node.moduleSpecifier), kind: "external" },
            typeOnly: node.importClause.isTypeOnly || specifier.isTypeOnly,
            imported: text(specifier.propertyName ?? specifier.name) } },
      });
    } else if (ts.isExportDeclaration(node) && node.exportClause) {
      if (ts.isNamedExports(node.exportClause)) node.exportClause.elements.forEach(({ name }) => exports.push({ name: name.text }));
      else exports.push({ name: node.exportClause.name.text });
    } else if (ts.isExportAssignment(node) && node.isExportEquals) exportAssignment = true;
    else if (kinds.has(ts.SyntaxKind[node.kind]) && node.name
      && node.modifiers?.some(({ kind }) => kind === ts.SyntaxKind.ExportKeyword)
      && !node.modifiers.some(({ kind }) => kind === ts.SyntaxKind.DefaultKeyword)) {
      exports.push({ name: node.name.text, declarationName: node.name.text });
    }
  }
  const names = new Map();
  const moduleDeclarations = [];
  const pending = [tree];
  while (pending.length) {
    const node = pending.pop();
    if (ts.isTypeReferenceNode(node) && ts.isIdentifier(node.typeName)) names.set(at.byte(node.getStart(tree)), node.typeName.text);
    if (ts.isModuleDeclaration(node) && ts.isStringLiteral(node.name)) moduleDeclarations.push(node.name.text);
    ts.forEachChild(node, (child) => { pending.push(child); });
  }
  return { projection, imports, exports, exportAssignment, names, moduleDeclarations };
}

/** Candidate inputs contain only original source bytes and Oxc syntax. */
export function projectOxcImportedTypeTargets(oxc, sources) {
  const inventory = sourceInventory([...sources.keys()]);
  const views = new Map([...sources].map(([source, raw]) => [source, oxcView(oxc, source, raw)]));
  const augmented = new Set();
  for (const [source, view] of views) for (const specifier of view.moduleDeclarations) {
    const resolution = resolveInventoryTarget(inventory, source, specifier);
    if (resolution.target) augmented.add(resolution.target);
  }
  return new Map([...views].map(([source, view]) => [source, {
    ...view.projection, references: view.projection.references.map((reference) => {
      const prior = reference.directTarget;
      let importedTarget;
      if (prior.outcome === "linked") importedTarget = excluded("same_file_declaration");
      else if (prior.reason !== "source_import") importedTarget = excluded(prior.reason);
      else {
        assert.ok(view.names.has(reference.start), "Missing Oxc import-reference name");
        const imported = view.imports.get(view.names.get(reference.start));
        if (!imported) importedTarget = excluded("non_named_import");
        else if (imported.importedName === "default") importedTarget = excluded("default_export", imported.binding);
        else {
          const binding = imported.binding;
          const resolution = resolveInventoryTarget(inventory, source, imported.specifier);
          if (resolution.excluded) importedTarget = excluded(resolution.excluded, binding);
          else if (!resolution.target) importedTarget = excluded("missing_module", binding);
          else {
            const targetView = views.get(resolution.target);
            const exported = targetView.exports.get(imported.importedName) ?? [];
            const declarations = targetView.projection.sourceBindings.filter(({ name }) => name === imported.importedName);
            if (augmented.has(resolution.target)) importedTarget = excluded("target_augmented", binding);
            else if (targetView.exportAssignment) importedTarget = excluded("export_assignment", binding);
            else if (targetView.projection.scopeProblems.length) importedTarget = excluded("target_scope_unqualified", binding);
            else if (!exported.length) importedTarget = excluded("no_direct_type_export", binding);
            else if (exported.length > 1) importedTarget = excluded("multiple_target_exports", binding);
            else if (!exported[0].declarationName) importedTarget = excluded("indirect_export", binding);
            else if (declarations.length !== 1) importedTarget = excluded("multiple_target_bindings", binding);
            else if (!declarations[0].target) importedTarget = excluded("no_direct_type_export", binding);
            else importedTarget = { outcome: "linked", binding, target: { source: resolution.target, ...declarations[0].target } };
          }
        }
      }
      return { ...reference, importedTarget };
    }),
  }]));
}

/** The expected eligibility uses TypeScript syntax and its path resolver, not symbols. */
function projectTypeScriptImportedTypeTargets(ts, sources) {
  const inventory = sourceInventory([...sources.keys()]);
  const views = new Map([...sources].map(([source, raw]) => [source, typeScriptView(ts, source, raw)]));
  const augmented = new Set();
  for (const [source, view] of views) for (const specifier of view.moduleDeclarations) {
    const resolution = resolveCompilerTarget(ts, inventory, source, specifier);
    if (resolution.target) augmented.add(resolution.target);
  }
  const result = new Map();
  for (const [source, view] of views) {
    const references = view.projection.references.map((reference) => {
      const prior = reference.directTarget;
      const finish = (importedTarget) => ({ ...reference, importedTarget });
      if (prior.outcome === "linked") return finish(excluded("same_file_declaration"));
      if (prior.reason !== "source_import") return finish(excluded(prior.reason));
      assert.ok(view.names.has(reference.start), "Missing TypeScript import-reference name");
      const imported = view.imports.find(({ localName }) => localName === view.names.get(reference.start));
      if (!imported) return finish(excluded("non_named_import"));
      const binding = imported.binding;
      if (imported.importedName === "default") return finish(excluded("default_export", binding));
      const resolution = resolveCompilerTarget(ts, inventory, source, imported.specifier);
      if (resolution.excluded) return finish(excluded(resolution.excluded, binding));
      if (resolution.target === null) return finish(excluded("missing_module", binding));
      const targetView = views.get(resolution.target);
      if (augmented.has(resolution.target)) return finish(excluded("target_augmented", binding));
      if (targetView.exportAssignment) return finish(excluded("export_assignment", binding));
      if (targetView.projection.scopeProblems.length) return finish(excluded("target_scope_unqualified", binding));
      const exported = targetView.exports.filter(({ name }) => name === imported.importedName);
      if (exported.length === 0) return finish(excluded("no_direct_type_export", binding));
      if (exported.length > 1) return finish(excluded("multiple_target_exports", binding));
      if (!exported[0].declarationName) return finish(excluded("indirect_export", binding));
      const matches = targetView.projection.sourceBindings.filter(({ name }) => name === exported[0].declarationName);
      if (matches.length !== 1) return finish(excluded("multiple_target_bindings", binding));
      if (!matches[0].target) return finish(excluded("no_direct_type_export", binding));
      return finish({ outcome: "linked", binding, target: { source: resolution.target, ...matches[0].target } });
    });
    result.set(source, { ...view.projection, references });
  }
  return result;
}

// A closed virtual host supplies only the complete pinned inventory, never a project,
// package, configuration or a path selected by the candidate.
function compilerTargets(ts, sources) {
  const inventory = sourceInventory([...sources.keys()]);
  const trees = new Map([...sources].map(([path, raw]) => {
    const name = posix.join(virtualRoot, path);
    return [name, ts.createSourceFile(name, raw.toString("utf8"), ts.ScriptTarget.Latest, true)];
  }));
  const relative = (path) => posix.relative(virtualRoot, posix.resolve(virtualRoot, path));
  const host = {
    getSourceFile: (path) => trees.get(path), getDefaultLibFileName: () => "",
    writeFile: () => { throw new Error("The imported-type oracle cannot emit files"); },
    getCurrentDirectory: () => virtualRoot, getDirectories: () => [],
    fileExists: (path) => trees.has(path), readFile: (path) => trees.get(path)?.text,
    directoryExists: (path) => path === "/" || inventory.directories.has(relative(path) || "."),
    getCanonicalFileName: (path) => path, useCaseSensitiveFileNames: () => true, getNewLine: () => "\n",
  };
  const program = ts.createProgram([...trees.keys()], {
    noLib: true, noEmit: true, types: [], target: ts.ScriptTarget.Latest, jsx: ts.JsxEmit.Preserve,
    module: ts.ModuleKind.ESNext, moduleResolution: ts.ModuleResolutionKind.Bundler,
    allowJs: true, allowImportingTsExtensions: true, resolveJsonModule: false,
    resolvePackageJsonExports: false, resolvePackageJsonImports: false,
  }, host);
  assert.deepEqual(program.getSourceFiles().map(({ fileName }) => fileName).sort(), [...trees.keys()].sort());
  const checker = program.getTypeChecker();
  const uses = new Map();
  for (const [path, tree] of trees) {
    const at = anchors(tree.text);
    const names = new Map();
    const pending = [tree];
    while (pending.length) {
      const node = pending.pop();
      if (ts.isTypeReferenceNode(node)) names.set(at.byte(node.getStart(tree)), node.typeName);
      ts.forEachChild(node, (child) => { pending.push(child); });
    }
    uses.set(relative(path), names);
  }
  return (source, start) => {
    const node = uses.get(source).get(start);
    assert.ok(node, "No compiler TypeReference at the original occurrence");
    const symbol = checker.getSymbolAtLocation(node);
    if (!symbol || !(symbol.flags & ts.SymbolFlags.Alias)) return { outcome: "unavailable", reason: "not_an_import_alias" };
    const declarations = checker.getAliasedSymbol(symbol).getDeclarations() ?? [];
    const targets = declarations.map((declaration) => {
      const tree = declaration.getSourceFile();
      const path = relative(tree.fileName);
      assert.ok(sources.has(path), "Compiler target left the pinned inventory");
      const kind = kinds.get(ts.SyntaxKind[declaration.kind]);
      if (!kind || !declaration.name) return null;
      const at = anchors(tree.text);
      return { source: path, kind, ...at.span(declaration.getStart(tree), declaration.end),
        name: at.text(declaration.name.getStart(tree), declaration.name.end) };
    });
    return { outcome: "observed", declarations: targets };
  };
}

export function compareImportedTypeTargets(ts, oxc, sources, oracle) {
  assert.equal(process.version, "v24.18.0");
  assert.equal(oracle.schema, 1);
  assert.equal(oracle.projection, "typescript-alias-compiler-bindings");
  assert.equal(oracle.oracle.typescript, ts.version);
  assert.equal(oracle.oracle.node, process.version);
  const paths = [...sources.keys()].sort();
  assert.ok(paths.length);
  assert.deepEqual(paths, oracle.files.map(({ source }) => source), "Compiler source inventory differs");
  assert.equal(paths.length, oracle.summary.files);
  assert.equal(paths.length, oracle.summary.observedFiles);
  const manifest = createHash("sha256");
  for (const [index, source] of paths.entries()) {
    const raw = sources.get(source), expected = oracle.files[index];
    const sha256 = createHash("sha256").update(raw).digest("hex");
    assert.equal(raw.length, expected.bytes);
    assert.equal(sha256, expected.sha256, `${source}: original bytes differ`);
    manifest.update(`${JSON.stringify(source)}\t${sha256}\n`);
  }
  const sourceManifestSha256 = manifest.digest("hex");
  assert.equal(sourceManifestSha256, oracle.sourceManifestSha256);
  const candidate = projectOxcImportedTypeTargets(oxc, sources);
  const expected = projectTypeScriptImportedTypeTargets(ts, sources);
  const compilerTarget = compilerTargets(ts, sources);
  const summary = { files: paths.length, exactFiles: 0, references: 0, sourceImports: 0, linked: 0,
    excluded: 0, disagreements: 0, byTargetKind: {}, exclusions: {} };
  const files = paths.map((source, index) => {
    const actual = candidate.get(source), reference = expected.get(source), prior = oracle.files[index];
    assert.equal(prior.status, "observed");
    const strip = ({ directTarget: _direct, importedTarget: _imported, ...written }) => written;
    const written = prior.references.map(({ bindings: _bindings, ...record }) => record);
    assert.deepEqual(actual.references.map(strip), written, `${source}: Oxc written inventory differs`);
    assert.deepEqual(reference.references.map(strip), written, `${source}: TypeScript written inventory differs`);
    const before = summary.disagreements;
    const structuralAgreement = isDeepStrictEqual(actual.sourceBindings, reference.sourceBindings)
      && isDeepStrictEqual(actual.scopeProblems, reference.scopeProblems);
    if (!structuralAgreement) summary.disagreements++;
    const references = actual.references.map((record, index) => {
      const wanted = reference.references[index].importedTarget;
      const compilerBindings = prior.references[index].bindings;
      assert.deepEqual(compilerBindings.map(({ start, end, text }) => ({ start, end, text })), record.name.parts);
      let importAgreement = true;
      if (wanted.binding) importAgreement = compilerBindings[0].outcome === "source_import_binding"
        && isDeepStrictEqual(compilerBindings[0].declarations, [wanted.binding]);
      let observed;
      if (wanted.outcome === "linked") {
        observed = compilerTarget(source, record.start);
        summary.linked++;
        summary.byTargetKind[wanted.target.kind] = (summary.byTargetKind[wanted.target.kind] ?? 0) + 1;
      } else {
        summary.excluded++;
        summary.exclusions[wanted.reason] = (summary.exclusions[wanted.reason] ?? 0) + 1;
      }
      if (reference.references[index].directTarget.reason === "source_import") summary.sourceImports++;
      summary.references++;
      const agreement = isDeepStrictEqual(record.importedTarget, wanted) && importAgreement
        && (!observed || isDeepStrictEqual(observed, { outcome: "observed", declarations: [wanted.target] }));
      if (!agreement) summary.disagreements++;
      return { ...strip(record), importedTarget: record.importedTarget, compilerBindings,
        ...(observed ? { compilerTarget: observed } : {}),
        ...(!agreement ? { disagreement: { expected: wanted, importAgreement } } : {}) };
    });
    if (summary.disagreements === before) summary.exactFiles++;
    return { source, bytes: prior.bytes, sha256: prior.sha256, references, ...(!structuralAgreement ? { structuralDisagreement: true } : {}) };
  });
  assert.equal(summary.references, oracle.summary.references, "Complete original denominator differs");
  assert.ok(["positive_references", "zero_references"].includes(oracle.expectation));
  assert.equal(summary.references === 0, oracle.expectation === "zero_references");
  return { schema: 1, projection: "typescript-imported-type-declaration-targets", sourceManifestSha256,
    expectation: oracle.expectation, frontends: { node: process.version, typescript: ts.version, oxc: "0.95.0" },
    scope: {
      references: "Every original alias RHS reference; only unique named imports in qualified direct alias scopes are eligible",
      targets: "Unique directly exported class/interface/type_alias/enum declarations in the captured source inventory",
      resolution: "The qualified case-sensitive inventory-only Bundler profile, without project/package/configuration inputs",
      boundaries: "No re-export traversal, namespace/default/import-equals target, type expansion, semantic validity, runtime or public graph admission",
    }, summary, files };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [typescript, oxc, root, pin, oraclePath, output, ...extra] = process.argv.slice(2);
  assert.ok(typescript && oxc && root && /^[a-f0-9]{64}$/u.test(pin) && oraclePath && output && !extra.length,
    "Usage: node compare_typescript_imported_type_targets.mjs TYPESCRIPT_DIR OXC_DIR SOURCE_ROOT SHA256 BINDING_ORACLE_JSON OUTPUT_JSON");
  const bytes = readFileSync(oraclePath), oracle = JSON.parse(bytes);
  assert.equal(oracle.sourceManifestSha256, pin);
  const sources = new Map(sourceFiles(root).map((source) => [source, readFileSync(join(root, source))]));
  const report = compareImportedTypeTargets(loadTypeScript(typescript), await loadOxc(oxc), sources, oracle);
  report.oracleSha256 = createHash("sha256").update(bytes).digest("hex");
  writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n");
  console.log(JSON.stringify(report.summary, null, 2));
  if (report.summary.disagreements) process.exitCode = 1;
}
