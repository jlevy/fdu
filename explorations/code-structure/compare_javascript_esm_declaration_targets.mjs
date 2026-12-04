// Qualify written relative ESM imports against authored declaration identifiers.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { isDeepStrictEqual } from "node:util";
import vm from "node:vm";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { assertPinnedNode, javascriptFilesBelow } from "./compare_javascript_esm_relative_targets.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";

const hash = (bytes) => createHash("sha256").update(bytes).digest("hex");
const tally = (map, key) => { map[key] = (map[key] ?? 0) + 1; };
const pushValue = (map, key, value) => {
  const values = map.get(key) ?? [];
  values.push(value);
  map.set(key, values);
};

function byteSpans(source) {
  const ascii = Buffer.byteLength(source) === source.length;
  const memo = new Map();
  const byte = (offset) => {
    if (ascii) return offset;
    if (!memo.has(offset)) memo.set(offset, Buffer.byteLength(source.slice(0, offset)));
    return memo.get(offset);
  };
  return (start, end) => [byte(start), byte(end)];
}

function typeScriptProgram(ts, filename, tree, text) {
  const options = { allowJs: true, noLib: true, noResolve: true, target: ts.ScriptTarget.Latest };
  const host = {
    getSourceFile: (name) => name === filename ? tree : undefined,
    getDefaultLibFileName: () => "",
    writeFile: () => { throw new Error("The export oracle cannot emit files"); },
    getCurrentDirectory: () => "",
    getDirectories: () => [],
    fileExists: (name) => name === filename,
    readFile: (name) => name === filename ? text : undefined,
    getCanonicalFileName: (name) => name,
    useCaseSensitiveFileNames: () => true,
    getNewLine: () => "\n",
  };
  return ts.createProgram([filename], options, host).getTypeChecker();
}

function typescriptBindingNames(ts, name, output) {
  if (ts.isIdentifier(name)) output.push(name);
  else for (const element of name.elements) if (ts.isBindingElement(element)) typescriptBindingNames(ts, element.name, output);
}

function typescriptImportBinding(ts, declaration) {
  return ts.isImportSpecifier(declaration) || ts.isImportClause(declaration) || ts.isNamespaceImport(declaration);
}

function authoredTypeScriptBinding(ts, declaration) {
  // The JavaScript checker also attaches expando writes to a symbol's declarations.
  // Only lexical declarations and import bindings can supply an authored target here.
  return ts.isVariableDeclaration(declaration) || ts.isBindingElement(declaration) ||
    ts.isFunctionDeclaration(declaration) || ts.isClassDeclaration(declaration) || typescriptImportBinding(ts, declaration);
}

const definition = (name, kind, declaration = null) => ({ name, kind, declaration });

/** Project source identifiers independently and use only local TypeScript symbols for export aliases. */
export function projectTypeScriptEsmDeclarations(ts, filename, text) {
  const tree = ts.createSourceFile(filename, text, ts.ScriptTarget.Latest, true);
  assert.equal(tree.parseDiagnostics.length, 0, `${filename}: TypeScript did not parse the verified source`);
  const span = byteSpans(text);
  const token = (node) => ({ name: node.text, span: span(node.getStart(tree), node.end) });
  const source = (node) => ({ specifier: node.text, span: span(node.getStart(tree), node.end) });
  const imports = [];
  const exports = [];
  const exportSources = [];
  const directNames = new Map();
  let checker;
  let moduleBindings;
  const getChecker = () => checker ??= typeScriptProgram(ts, filename, tree, text);
  const authoredDeclarations = (symbol) => (symbol?.declarations ?? []).filter((declaration) => authoredTypeScriptBinding(ts, declaration));
  function directExport(exported, name) {
    // The export symbol can omit later `var` declarations of the same local
    // binding. Ask the checker for the module scope's symbol instead.
    moduleBindings ??= new Map(getChecker().getSymbolsInScope(tree, ts.SymbolFlags.Value | ts.SymbolFlags.ExportValue)
      .map((symbol) => [symbol.getName(), symbol]));
    const declarations = authoredDeclarations(moduleBindings.get(name.text));
    if (declarations.length > 1) return definition(exported, "multiple_declarations");
    const direct = directNames.get(declarations[0]?.name);
    if (!direct) return definition(exported, "unavailable_local_declaration");
    return definition(exported, "declaration", direct);
  }

  for (const node of tree.statements) {
    if (ts.isVariableStatement(node)) {
      const names = [];
      for (const item of node.declarationList.declarations) typescriptBindingNames(ts, item.name, names);
      for (const name of names) directNames.set(name, { kind: "variable", ...token(name) });
    } else if (node.name && (ts.isFunctionDeclaration(node) || ts.isClassDeclaration(node))) {
      directNames.set(node.name, { kind: ts.isFunctionDeclaration(node) ? "function" : "class", ...token(node.name) });
    }
  }

  for (const node of tree.statements) {
    if (ts.isImportDeclaration(node)) {
      const clause = node.importClause;
      const bindings = [];
      if (clause?.name) bindings.push({ kind: "default", imported: { name: "default", span: null }, local: token(clause.name) });
      const named = clause?.namedBindings;
      if (named && ts.isNamespaceImport(named)) bindings.push({ kind: "namespace", imported: null, local: token(named.name) });
      else for (const member of named?.elements ?? []) {
        bindings.push({ kind: "named", imported: token(member.propertyName ?? member.name), local: token(member.name) });
      }
      imports.push({ ...source(node.moduleSpecifier), configured: !!(node.attributes?.elements.length || clause?.phaseModifier), bindings });
      continue;
    }
    if (ts.isExportDeclaration(node)) {
      if (node.moduleSpecifier) {
        const kind = !node.exportClause ? "star_reexport" : ts.isNamespaceExport(node.exportClause) ? "namespace_reexport" : "named_reexport";
        exportSources.push({ ...source(node.moduleSpecifier), kind });
        if (kind === "namespace_reexport") exports.push(definition(node.exportClause.name.text, kind));
        if (kind === "named_reexport") {
          for (const element of node.exportClause.elements) exports.push(definition(element.name.text, kind));
        }
      } else if (node.exportClause && ts.isNamedExports(node.exportClause)) {
        for (const element of node.exportClause.elements) {
          const name = element.name.text;
          const declarations = authoredDeclarations(getChecker().getExportSpecifierLocalTargetSymbol(element));
          if (declarations.length > 1) exports.push(definition(name, "multiple_declarations"));
          else {
            const declaration = declarations[0];
            const direct = directNames.get(declaration?.name);
            if (direct) exports.push(definition(name, "declaration", direct));
            else if (declaration && typescriptImportBinding(ts, declaration)) {
              exports.push(definition(name, "imported_reexport"));
            } else exports.push(definition(name, "unavailable_local_declaration"));
          }
        }
      }
      continue;
    }
    if (ts.isExportAssignment(node)) {
      exports.push(definition("default", "default_expression"));
      continue;
    }
    const modifiers = ts.canHaveModifiers(node) ? ts.getModifiers(node) ?? [] : [];
    if (!modifiers.some(({ kind }) => kind === ts.SyntaxKind.ExportKeyword)) continue;
    const defaultExport = modifiers.some(({ kind }) => kind === ts.SyntaxKind.DefaultKeyword);
    if (ts.isVariableStatement(node)) {
      const names = [];
      for (const item of node.declarationList.declarations) typescriptBindingNames(ts, item.name, names);
      for (const name of names) exports.push(directExport(name.text, name));
    } else if (ts.isFunctionDeclaration(node) || ts.isClassDeclaration(node)) {
      if (node.name) exports.push(directExport(defaultExport ? "default" : node.name.text, node.name));
      else exports.push(definition("default", "anonymous_default_declaration"));
    }
  }
  return { imports, exports, exportSources };
}

function oxcBindingNames(pattern, result) {
  switch (pattern.type) {
    case "Identifier": result.push(pattern); break;
    case "AssignmentPattern": oxcBindingNames(pattern.left, result); break;
    case "RestElement": oxcBindingNames(pattern.argument, result); break;
    case "ArrayPattern":
      for (const element of pattern.elements) if (element) oxcBindingNames(element, result);
      break;
    case "ObjectPattern":
      for (const property of pattern.properties) {
        oxcBindingNames(property.type === "RestElement" ? property.argument : property.value, result);
      }
      break;
    default: throw new Error(`Unsupported JavaScript binding pattern: ${pattern.type}`);
  }
}

function oxcDirectDeclarations(statement) {
  const node = statement.type === "ExportNamedDeclaration" || statement.type === "ExportDefaultDeclaration"
    ? statement.declaration : statement;
  if (node?.type === "VariableDeclaration") {
    const names = [];
    for (const declaration of node.declarations) oxcBindingNames(declaration.id, names);
    return names.map((name) => ({ kind: "variable", name }));
  }
  if (node?.id && node.type === "FunctionDeclaration") return [{ kind: "function", name: node.id }];
  if (node?.id && node.type === "ClassDeclaration") return [{ kind: "class", name: node.id }];
  return [];
}

function oxcModuleVarOccurrences(statements) {
  const names = new Map();
  const pending = [...statements];
  while (pending.length) {
    const node = pending.pop();
    if (["FunctionDeclaration", "FunctionExpression", "ArrowFunctionExpression", "ClassDeclaration", "ClassExpression"].includes(node.type)) continue;
    if (node.type === "VariableDeclaration" && node.kind === "var") {
      const identifiers = [];
      for (const declaration of node.declarations) oxcBindingNames(declaration.id, identifiers);
      for (const identifier of identifiers) names.set(identifier.name, (names.get(identifier.name) ?? 0) + 1);
      continue;
    }
    for (const value of Object.values(node)) {
      if (Array.isArray(value)) {
        for (const child of value) if (typeof child?.type === "string") pending.push(child);
      } else if (typeof value?.type === "string") pending.push(value);
    }
  }
  return names;
}

/** Project the same records from ESTree using written module-local declarations. */
export function projectOxcEsmDeclarations(oxc, filename, text) {
  const parsed = oxc.parseSync(filename, text, { astType: "ts" });
  assert.equal(parsed.errors.length, 0, `${filename}: Oxc did not parse the verified source`);
  const statements = parsed.program.body;
  const span = byteSpans(text);
  const token = (node) => ({ name: node.type === "Literal" ? node.value : node.name, span: span(node.start, node.end) });
  const source = (node) => ({ specifier: node.value, span: span(node.start, node.end) });
  const imports = [];
  const exports = [];
  const exportSources = [];
  const locals = new Map();
  const imported = new Set();
  const vars = oxcModuleVarOccurrences(statements);
  const multipleDeclarations = (name) => Math.max(locals.get(name)?.length ?? 0, vars.get(name) ?? 0) > 1;
  function directExport(exported, { kind, name }) {
    if (multipleDeclarations(name.name)) return definition(exported, "multiple_declarations");
    return definition(exported, "declaration", { kind, ...token(name) });
  }

  for (const node of statements) {
    if (node.type === "ImportDeclaration") for (const specifier of node.specifiers) imported.add(specifier.local.name);
    for (const { kind, name } of oxcDirectDeclarations(node)) pushValue(locals, name.name, { kind, ...token(name) });
  }
  for (const node of statements) {
    if (node.type === "ImportDeclaration") {
      const bindings = node.specifiers.map((specifier) => {
        const local = token(specifier.local);
        if (specifier.type === "ImportDefaultSpecifier") return { kind: "default", imported: { name: "default", span: null }, local };
        if (specifier.type === "ImportNamespaceSpecifier") return { kind: "namespace", imported: null, local };
        return { kind: "named", imported: token(specifier.imported), local };
      });
      imports.push({ ...source(node.source), configured: !!(node.attributes?.length || node.phase), bindings });
    } else if (node.type === "ExportAllDeclaration") {
      const kind = node.exported ? "namespace_reexport" : "star_reexport";
      exportSources.push({ ...source(node.source), kind });
      if (node.exported) exports.push(definition(token(node.exported).name, kind));
    } else if (node.type === "ExportDefaultDeclaration") {
      const [direct] = oxcDirectDeclarations(node);
      if (direct) exports.push(directExport("default", direct));
      else if (node.declaration.type === "FunctionDeclaration" || node.declaration.type === "ClassDeclaration") {
        exports.push(definition("default", "anonymous_default_declaration"));
      } else exports.push(definition("default", "default_expression"));
    } else if (node.type === "ExportNamedDeclaration") {
      if (node.source) exportSources.push({ ...source(node.source), kind: "named_reexport" });
      for (const direct of oxcDirectDeclarations(node)) exports.push(directExport(direct.name.name, direct));
      for (const specifier of node.specifiers) {
        const exported = token(specifier.exported).name;
        const local = token(specifier.local).name;
        const direct = locals.get(local) ?? [];
        if (node.source) exports.push(definition(exported, "named_reexport"));
        else if (imported.has(local)) exports.push(definition(exported, "imported_reexport"));
        else if (multipleDeclarations(local)) exports.push(definition(exported, "multiple_declarations"));
        else if (direct.length === 1) exports.push(definition(exported, "declaration", direct[0]));
        else exports.push(definition(exported, "unavailable_local_declaration"));
      }
    }
  }
  return { imports, exports, exportSources };
}

/** Compile source text in module grammar without linking or evaluating anything. */
export function esmSyntax(filename, text) {
  assert.equal(typeof vm.SourceTextModule, "function", "Pass --experimental-vm-modules for the ESM syntax gate");
  try {
    new vm.SourceTextModule(text, { identifier: filename });
    return { status: "accepted" };
  } catch (error) {
    if (error instanceof SyntaxError) return { status: "syntax_refused", reason: error.message };
    throw error;
  }
}

function replay(script, options, output, expected) {
  const path = fileURLToPath(new URL(script, import.meta.url));
  const child = spawnSync(process.execPath, ["--experimental-import-meta-resolve", path, ...options, output], {
    encoding: "utf8", maxBuffer: 1024 * 1024, timeout: 90_000,
  });
  if (child.error) throw child.error;
  assert.equal(child.status, 0, child.stderr || child.stdout || child.signal);
  const generated = readFileSync(output);
  assert.ok(generated.equals(expected), `${script}: receipt differs from replay on the pinned original bytes`);
  return JSON.parse(generated);
}

/** Reproduce both complete upstream receipts before using any path as a target. */
export function replayEsmReceipts(typescript, oxc, root, pin, written, paths) {
  const work = mkdtempSync(join(tmpdir(), "fdu-esm-receipts-"));
  try {
    const imports = join(work, "written.json");
    replay("collect_js_ts_import_oracle.mjs", [oxc, root, "javascript"], imports, written);
    return replay("compare_javascript_esm_relative_targets.mjs", [typescript, root, pin, imports], join(work, "paths.json"), paths);
  } finally {
    rmSync(work, { recursive: true });
  }
}

const anchor = ([start, end]) => `${start}:${end}`;
const outcome = (status) => ({ status });

export function joinDeclarationTarget(importer, request, member, path, modules) {
  if (importer.syntax.status !== "accepted") return outcome("importer_unavailable");
  if (request.configured) return outcome("configured_import");
  if (member.kind === "namespace") return outcome("namespace_import");
  if (member.kind === "no_bindings") return outcome("import_without_bindings");
  if (path.status !== "resolved") return { status: `path_${path.status}`, ...(path.reason ? { reason: path.reason } : {}) };
  const target = modules.get(path.path);
  assert.ok(target, `Resolved source is missing from the verified inventory: ${path.path}`);
  if (target.syntax.status !== "accepted") return { status: "target_unavailable", path: path.path };
  const exported = target.facts.exports.find(({ name }) => name === member.imported.name);
  if (exported?.declaration) return { status: "linked", path: path.path, declaration: exported.declaration };
  if (exported) return { status: exported.kind, path: path.path };
  const mayBeStar = member.imported.name !== "default" && target.facts.exportSources.some(({ kind }) => kind === "star_reexport");
  return { status: mayBeStar ? "star_reexport_unresolved" : "missing_export", path: path.path };
}

function verifyStatementAnchors(facts, pathFile, authority) {
  const statics = pathFile.occurrences.filter(({ kind }) => kind === "static_import");
  const reexports = pathFile.occurrences.filter(({ kind }) => kind === "export_from");
  const written = ({ start, end, specifier }) => ({ span: [start, end], specifier });
  assert.deepEqual(facts.imports.map(({ span, specifier }) => ({ span, specifier })), statics.map(written),
    `${pathFile.source}: importer literal anchors differ from path evidence`);
  assert.deepEqual(facts.exportSources.map(({ span, specifier }) => ({ span, specifier })), reexports.map(written),
    `${pathFile.source}: export-from literal anchors differ from path evidence`);
  return new Map(statics.map((entry) => [anchor([entry.start, entry.end]), entry[authority] ?? entry.candidate]));
}

function compareCorpus(ts, oxc, root, pathReport) {
  const paths = javascriptFilesBelow(root);
  assert.deepEqual(paths, pathReport.files.map(({ source }) => source));
  const reference = new Map();
  const candidate = new Map();
  const files = [];
  const summary = {
    files: paths.length, exactFiles: 0, disagreements: 0, syntax: Object.create(null),
    moduleOccurrences: Object.create(null), bindings: Object.create(null),
    reexportStatements: Object.create(null), outcomes: Object.create(null),
    linkedKinds: Object.create(null), linkedDeclarationKinds: Object.create(null), pathExclusions: Object.create(null),
  };
  for (const file of pathReport.files) {
    const raw = readFileSync(join(root, file.source));
    assert.equal(raw.length, file.bytes);
    assert.equal(hash(raw), file.sha256, `${file.source}: original bytes changed after receipt replay`);
    const text = raw.toString("utf8");
    const syntax = file.role === "esm_policy" ? esmSyntax(file.source, text) : { status: file.role };
    tally(summary.syntax, syntax.status);
    const expected = projectTypeScriptEsmDeclarations(ts, file.source, text);
    const actual = projectOxcEsmDeclarations(oxc, file.source, text);
    const expectedPaths = verifyStatementAnchors(expected, file, "reference");
    const actualPaths = verifyStatementAnchors(actual, file, "candidate");
    reference.set(file.source, { syntax, facts: expected, paths: expectedPaths });
    candidate.set(file.source, { syntax, facts: actual, paths: actualPaths });
    const record = { source: file.source, bytes: file.bytes, sha256: file.sha256, syntax };
    if (!isDeepStrictEqual(expected, actual)) record.projectionDisagreement = { expected, actual };
    for (const { kind } of file.occurrences) tally(summary.moduleOccurrences, kind);
    for (const { kind } of actual.exportSources) tally(summary.reexportStatements, kind);
    files.push(record);
  }

  function projectLinks(modules, file) {
    const importer = modules.get(file.source);
    return importer.facts.imports.flatMap((request) => {
      const path = importer.paths.get(anchor(request.span));
      const bindings = request.bindings.length ? request.bindings : [{ kind: "no_bindings", imported: null, local: null }];
      return bindings.map((binding) => ({
        specifier: request.specifier, literalSpan: request.span, ...binding,
        result: joinDeclarationTarget(importer, request, binding, path, modules),
      }));
    });
  }
  for (const file of files) {
    const expected = projectLinks(reference, file);
    const actual = projectLinks(candidate, file);
    if (!isDeepStrictEqual(expected, actual)) file.linkDisagreement = { expected, actual };
    if (file.projectionDisagreement || file.linkDisagreement) summary.disagreements++;
    else summary.exactFiles++;
    for (const link of actual) {
      tally(summary.bindings, link.kind);
      tally(summary.outcomes, link.result.status);
      if (link.result.status === "linked") {
        tally(summary.linkedKinds, link.kind);
        tally(summary.linkedDeclarationKinds, link.result.declaration.kind);
      }
      if (link.result.reason) tally(summary.pathExclusions, link.result.reason);
    }
    file.links = actual;
  }
  return { summary, files };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [typescript, oxc, root, pin, writtenPath, pathsPath, output, ...extra] = process.argv.slice(2);
  assert.ok(typescript && oxc && root && /^[a-f0-9]{64}$/u.test(pin) && writtenPath && pathsPath && output && !extra.length,
    "Usage: node --experimental-vm-modules --experimental-import-meta-resolve compare_javascript_esm_declaration_targets.mjs TYPESCRIPT_DIR OXC_DIR SOURCE_ROOT SOURCE_SHA256 WRITTEN_JSON PATH_JSON OUTPUT_JSON");
  assertPinnedNode();
  const written = readFileSync(writtenPath);
  const paths = readFileSync(pathsPath);
  const pathReport = replayEsmReceipts(typescript, oxc, root, pin, written, paths);
  const report = {
    schema: 1, projection: "javascript-esm-declaration-targets", sourceManifestSha256: pin,
    writtenReceiptSha256: hash(written), pathReceiptSha256: hash(paths),
    oracle: { typescript: "5.9.3", oxc: "0.95.0", node: process.version },
    scope: {
      imports: "named and default static imports through qualified finite relative ESM paths",
      targets: "authored named top-level function, class and variable identifiers, directly exported or exposed by a local export list",
      ranges: "half-open original UTF-8 byte ranges for the module literal, imported name, local binding and target declaration",
      outcomes: "namespace imports, configured imports, literal dynamic requests, unavailable targets, anonymous or expression defaults and remote or star re-exports are accounted for without following an export chain",
    },
    ...compareCorpus(loadTypeScript(typescript), await loadOxc(oxc), root, pathReport),
  };
  writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n");
  console.log(JSON.stringify(report.summary, null, 2));
  if (!report.summary.outcomes.linked || report.summary.disagreements) process.exitCode = 1;
}
