// Compare authored JavaScript heritage and a finite lexical class-edge projection.
import assert from "node:assert/strict";
import { isUtf8 } from "node:buffer";
import { createHash } from "node:crypto";
import { readdirSync, readFileSync } from "node:fs";
import { extname, join, posix, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { isDeepStrictEqual } from "node:util";
import { compileFunction } from "node:vm";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";

const nodeVersion = "v24.18.0";
const wrapperParameters = ["exports", "require", "module", "__filename", "__dirname"];
const header = `(function(${wrapperParameters.join(", ")}) {\n`;
const extensions = { commonjs: new Set([".js", ".cjs"]), jsx: new Set([".jsx"]) };
const legacyLiteralDiagnostics = new Set([1121, 1487, 1488, 1489]);

function byteRange(source, prefix) {
  const ascii = Buffer.byteLength(source) === source.length;
  const offsets = new Map();
  const byte = (position) => {
    const offset = position - prefix;
    assert.ok(offset >= 0 && offset <= source.length, "JavaScript heritage anchor left original input");
    if (ascii) return offset;
    if (!offsets.has(offset)) offsets.set(offset, Buffer.byteLength(source.slice(0, offset)));
    return offsets.get(offset);
  };
  return (start, end) => [byte(start), byte(end)];
}

function oxcTarget(owner, reference, bindings) {
  if (reference.shape === "null_literal") return { status: "null_literal" };
  if (!reference.identifier) return { status: "expression" };
  if (!bindings) return { status: "outside_class_statement_list" };
  const local = bindings.get(reference.identifier.name) ?? [];
  if (local.length > 1) return { status: "multiple_local_classes" };
  if (!local.length) return { status: "no_class_in_same_scope" };
  const [declaration] = local;
  const order = declaration.span[0] === owner.name?.span[0] ? "self"
    : declaration.span[0] < owner.bodyStart ? "earlier" : "later";
  return { status: "same_file_class", declaration, order };
}

function typeScriptChecker(ts, filename, tree, source) {
  const options = { allowJs: true, noLib: true, noResolve: true, moduleDetection: ts.ModuleDetectionKind.Force };
  const host = {
    getSourceFile: (path) => path === filename ? tree : undefined,
    getDefaultLibFileName: () => "",
    writeFile: () => { throw new Error("The JavaScript class oracle cannot emit files"); },
    getCurrentDirectory: () => "",
    getDirectories: () => [],
    fileExists: (path) => path === filename,
    readFile: (path) => path === filename ? source : undefined,
    getCanonicalFileName: (path) => path,
    useCaseSensitiveFileNames: () => true,
    getNewLine: () => "\n",
  };
  return ts.createProgram([filename], options, host).getTypeChecker();
}

function projectTypeScript(ts, filename, source, range, mode) {
  const virtual = `/fdu-class-heritage${extname(filename)}`;
  const tree = ts.createSourceFile(virtual, source, ts.ScriptTarget.Latest, true,
    mode === "jsx" ? ts.ScriptKind.JSX : ts.ScriptKind.JS);
  const diagnostics = tree.parseDiagnostics.filter(({ code }) => mode !== "commonjs" || !legacyLiteralDiagnostics.has(code));
  if (diagnostics.length) return { status: "oracle_refused", diagnostics: diagnostics.map(({ code }) => code) };
  const statements = mode === "commonjs" ? tree.statements[0].expression.expression.body.statements : tree.statements;
  const direct = new Set(statements.filter(ts.isClassDeclaration));
  const span = (node) => range(node.getStart(tree), node.end);
  const token = (node) => ({ name: node.text, span: span(node) });
  let checker;

  function binding(owner, base) {
    if (base.kind === ts.SyntaxKind.NullKeyword) return { status: "null_literal" };
    if (!ts.isIdentifier(base)) return { status: "expression" };
    if (!ts.isClassDeclaration(owner) || !(direct.has(owner) || ts.isBlock(owner.parent))) {
      return { status: "outside_class_statement_list" };
    }
    checker ??= typeScriptChecker(ts, virtual, tree, source);
    const symbol = checker.resolveName(base.text, base, ts.SymbolFlags.Value, true);
    const classes = (symbol?.declarations ?? []).filter((node) => ts.isClassDeclaration(node) && node.parent === owner.parent && node.name);
    if (!classes.length) return { status: "no_class_in_same_scope" };
    if (classes.length !== 1) return { status: "multiple_local_classes" };
    const [declaration] = classes;
    const order = declaration === owner ? "self" : declaration.pos < owner.pos ? "earlier" : "later";
    return { status: "same_file_class", declaration: token(declaration.name), order };
  }

  const references = [];
  const pending = [...statements];
  while (pending.length) {
    const node = pending.pop();
    ts.forEachChild(node, (child) => { pending.push(child); });
    if (!ts.isClassLike(node)) continue;
    const clauses = node.heritageClauses ?? [];
    if (!clauses.length) continue;
    if (clauses.length !== 1 || clauses[0].token !== ts.SyntaxKind.ExtendsKeyword || clauses[0].types.length !== 1 ||
      clauses[0].types[0].typeArguments) return { status: "oracle_refused", reason: "Expected JavaScript class extends syntax" };
    const expression = clauses[0].types[0].expression;
    let base = expression;
    while (ts.isParenthesizedExpression(base)) base = base.expression;
    const identifier = ts.isIdentifier(base) ? token(base) : null;
    const shape = identifier ? "identifier" : base.kind === ts.SyntaxKind.NullKeyword ? "null_literal" : "expression";
    const reference = { shape, span: span(expression), identifier };
    const bodyStart = node.members.pos - 1;
    assert.equal(source[bodyStart], "{", "TypeScript class body has no opening-brace anchor");
    const owner = {
      scope: direct.has(node) ? "direct_declaration" : ts.isClassDeclaration(node) ? "nested_declaration" : "expression",
      name: node.name ? token(node.name) : null,
      bodyStart: range(bodyStart, bodyStart)[0],
    };
    references.push({ owner, reference, target: binding(node, base) });
  }
  return { status: "projected", references: orderReferences(references) };
}

function oxcChildren(node, pending) {
  for (const field of Object.values(node)) {
    if (Array.isArray(field)) {
      for (const child of field) if (typeof child?.type === "string") pending.push(child);
    } else if (typeof field?.type === "string") pending.push(field);
  }
}

function projectOxc(oxc, filename, source, range, mode) {
  const parsed = oxc.parseSync(filename, source, {
    lang: mode === "jsx" ? "jsx" : "js", sourceType: mode === "jsx" ? "module" : "script", showSemanticErrors: true,
  });
  if (parsed.errors.length) return { status: "candidate_refused", diagnostics: parsed.errors };
  let statements = parsed.program.body;
  if (mode === "commonjs") {
    const wrapper = statements[0].expression.expression;
    assert.equal(wrapper.type, "FunctionExpression");
    statements = wrapper.body.body;
  }
  const direct = new Set();
  const span = (node) => range(node.start, node.end);
  const token = (node) => ({ name: node.name, span: span(node) });
  const classScopes = new Map();
  function indexClassList(body, sourceList = false) {
    const bindings = new Map();
    for (const statement of body) {
      const node = statement.type === "ExportDefaultDeclaration" || statement.type === "ExportNamedDeclaration"
        ? statement.declaration : statement;
      if (node?.type !== "ClassDeclaration") continue;
      classScopes.set(node, bindings);
      if (sourceList) direct.add(node);
      if (!node.id) continue;
      const name = token(node.id);
      const matches = bindings.get(name.name) ?? [];
      matches.push(name);
      bindings.set(name.name, matches);
    }
  }
  indexClassList(statements, true);

  const references = [];
  const pending = [...statements];
  while (pending.length) {
    const node = pending.pop();
    oxcChildren(node, pending);
    if (node.type === "BlockStatement" || node.type === "StaticBlock") indexClassList(node.body);
    if ((node.type !== "ClassDeclaration" && node.type !== "ClassExpression") || !node.superClass) continue;
    const expression = node.superClass;
    let base = expression;
    while (base.type === "ParenthesizedExpression") base = base.expression;
    const identifier = base.type === "Identifier" ? token(base) : null;
    const shape = identifier ? "identifier" : base.type === "Literal" && base.raw === "null" ? "null_literal" : "expression";
    const reference = { shape, span: span(expression), identifier };
    assert.equal(source[node.body.start], "{", "Oxc class body has no opening-brace anchor");
    const owner = {
      scope: direct.has(node) ? "direct_declaration" : node.type === "ClassDeclaration" ? "nested_declaration" : "expression",
      name: node.id ? token(node.id) : null,
      bodyStart: span(node.body)[0],
    };
    references.push({ owner, reference, target: oxcTarget(owner, reference, classScopes.get(node)) });
  }
  return { status: "projected", references: orderReferences(references) };
}

function orderReferences(references) {
  return references.sort((a, b) => a.reference.span[0] - b.reference.span[0] || a.reference.span[1] - b.reference.span[1]);
}

export function compareClassExtendsSource(ts, oxc, path, mode, raw) {
  if (!Object.hasOwn(extensions, mode) || !extensions[mode].has(extname(path)) || !isUtf8(raw)) {
    return { status: "source_refused", reason: "Expected UTF-8 source in the registered JavaScript dialect" };
  }
  const original = raw.toString("utf8");
  const commonjs = mode === "commonjs";
  if (commonjs) {
    try {
      compileFunction(original, wrapperParameters, { filename: path });
    } catch (error) {
      if (error instanceof SyntaxError) return { status: "source_refused", reason: error.message };
      throw error;
    }
  }
  const body = commonjs && original.startsWith("#!") ? "//" + original.slice(2) : original;
  const source = commonjs ? header + body + "\n});" : body;
  const range = byteRange(original, commonjs ? header.length : 0);
  const reference = projectTypeScript(ts, path, source, range, mode);
  const candidate = projectOxc(oxc, path, source, range, mode);
  if (reference.status !== "projected" || !isDeepStrictEqual(reference, candidate)) return { status: "disagreement", reference, candidate };
  return { status: "exact", references: candidate.references };
}

function inventory(root, mode) {
  const paths = [];
  const pending = [""];
  while (pending.length) {
    const directory = pending.pop();
    for (const entry of readdirSync(join(root, directory), { withFileTypes: true })) {
      const path = posix.join(directory, entry.name);
      if (entry.isDirectory()) pending.push(path);
      else if (entry.isFile() && extensions[mode].has(extname(path))) paths.push(path);
    }
  }
  return paths.sort();
}

function compareCorpus(ts, oxc, root, mode, pin) {
  const paths = inventory(root, mode);
  assert.ok(paths.length, "No JavaScript filenames in the supplied inventory");
  const manifest = createHash("sha256");
  const originals = paths.map((path) => {
    const raw = readFileSync(join(root, path));
    const sha256 = createHash("sha256").update(raw).digest("hex");
    manifest.update(`${JSON.stringify(path)}\t${sha256}\n`);
    return { path, raw, sha256 };
  });
  const sourceManifestSha256 = manifest.digest("hex");
  assert.equal(sourceManifestSha256, pin, "JavaScript source inventory differs");
  const files = originals.map(({ path, raw, sha256 }) => ({
    path, bytes: raw.length, sha256, ...compareClassExtendsSource(ts, oxc, path, mode, raw),
  }));
  const counts = () => Object.create(null);
  const tally = (totals, key) => { totals[key] = (totals[key] ?? 0) + 1; };
  const summary = {
    files: files.length, exactFiles: 0, filesWithReferences: 0, references: 0, linked: 0,
    scopes: counts(), shapes: counts(), outcomes: counts(), targetOrder: counts(), failures: counts(),
  };
  for (const file of files) {
    if (file.status !== "exact") { tally(summary.failures, file.status); continue; }
    summary.exactFiles++;
    if (file.references.length) summary.filesWithReferences++;
    for (const item of file.references) {
      summary.references++;
      tally(summary.scopes, item.owner.scope);
      tally(summary.shapes, item.reference.shape);
      tally(summary.outcomes, item.target.status);
      if (item.target.status === "same_file_class") { summary.linked++; tally(summary.targetOrder, item.target.order); }
    }
  }
  return {
    schema: 1, projection: "javascript-authored-class-extends", mode, sourceManifestSha256,
    frontends: { node: process.version, typescript: ts.version, oxc: "0.95.0" },
    scope: {
      references: "every written class extends expression in admitted JavaScript or JSX",
      links: "bare or parenthesized identifier between class declarations in the same source or explicit block statement list",
      anchors: "half-open original UTF-8 byte spans; bodyStart is the starting byte of the class opening brace",
      order: "lexical anchor order, including later declaration and self-reference; no runtime superclass or initialization claim",
      exclusions: "class expression owners, switch case lists, dynamic expressions, outer and imported targets, aliases, mutation and evaluation",
    },
    summary, files,
  };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [typescript, oxc, mode, root, pin, output, ...extra] = process.argv.slice(2);
  assert.ok(typescript && oxc && Object.hasOwn(extensions, mode) && root && /^[a-f0-9]{64}$/u.test(pin) && output && !extra.length,
    "Usage: node compare_javascript_class_extends.mjs TYPESCRIPT_DIR OXC_DIR commonjs|jsx SOURCE_ROOT SOURCE_SHA256 OUTPUT_JSON");
  assert.equal(process.version, nodeVersion, "Use the pinned Node syntax oracle");
  const report = compareCorpus(loadTypeScript(typescript), await loadOxc(oxc), root, mode, pin);
  writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n");
  console.log(JSON.stringify(report.summary, null, 2));
  if (!report.summary.references || report.summary.exactFiles !== report.summary.files) process.exitCode = 1;
}
