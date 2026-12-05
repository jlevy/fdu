// Independent TypeScript projection of immediate source-statement arrow bindings.
// No tsconfig, imported modules, default libraries or source evaluation.
import { isUtf8 } from "node:buffer";
import { extname } from "node:path";

export const javascriptExtensions = new Set([".js", ".jsx", ".mjs", ".cjs"]);

function declarationKind(ts, list) {
  if (list.flags & ts.NodeFlags.Using) return undefined;
  if (list.flags & ts.NodeFlags.Const) return "const";
  if (list.flags & ts.NodeFlags.Let) return "let";
  return "var";
}

const nonFunctionContext = { inFunction: false, allowAwait: false, allowYield: false };

// TypeScript's syntactic diagnostics omit these contextual grammar restrictions.
// A method's computed name is evaluated in the outer context; its parameters and
// body are separate contexts. Class field initializers and static blocks reset it.
function childContext(ts, node, child, context) {
  if (ts.isClassStaticBlockDeclaration(node)
    || (ts.isPropertyDeclaration(node) && child === node.initializer)) return nonFunctionContext;
  if (ts.isFunctionLike(node)) {
    if (ts.isParameter(child)) return nonFunctionContext;
    if (child === node.body) return {
      inFunction: true,
      allowAwait: ts.getModifiers(node)?.some(({ kind }) => kind === ts.SyntaxKind.AsyncKeyword) ?? false,
      allowYield: !!node.asteriskToken,
    };
  }
  return context;
}

// Syntactic diagnostics can accept import/value redeclarations. The pinned
// binder records both declarations in the module's local symbol table, including
// var declarations hoisted out of statements but not out of functions or classes.
function hasImportBindingConflict(ts, tree) {
  const names = new Set();
  const repeated = (identifier) => {
    if (!identifier) return false;
    const name = identifier.escapedText;
    if (names.has(name)) return true;
    names.add(name);
    return false;
  };
  for (const statement of tree.statements) {
    if (!ts.isImportDeclaration(statement) || !statement.importClause) continue;
    const { name, namedBindings } = statement.importClause;
    if (repeated(name)) return true;
    if (namedBindings && ts.isNamespaceImport(namedBindings) && repeated(namedBindings.name)) return true;
    if (namedBindings && ts.isNamedImports(namedBindings) &&
        namedBindings.elements.some(({ name }) => repeated(name))) return true;
  }
  if (!names.size) return false;

  // No resolution or semantic diagnostics are needed. Exported declarations
  // may appear as ExportValue in the local table even when their export symbol
  // has the specific Variable, Class or Function flag.
  ts.bindSourceFile(tree, {});
  const valueFlags = ts.SymbolFlags.Variable | ts.SymbolFlags.Class |
    ts.SymbolFlags.Function | ts.SymbolFlags.ExportValue;
  for (const name of names) {
    if ((tree.locals.get(name)?.flags ?? 0) & valueFlags) return true;
  }
  return false;
}

/** Validate once and retain the source, AST and traversal census for projections. */
export function admitJavaScript(ts, filename, raw) {
  const refused = (diagnostics) => ({ status: "source_refused", diagnostics });
  if (!javascriptExtensions.has(extname(filename)) || !Buffer.isBuffer(raw) || !isUtf8(raw)) {
    return refused(["Expected original UTF-8 JavaScript bytes"]);
  }
  const source = raw.toString("utf8");
  // JSX is registered for every JavaScript extension, including .cjs script grammar.
  const tree = ts.createSourceFile(filename, source, ts.ScriptTarget.Latest, true, ts.ScriptKind.JSX);
  const host = {
    getSourceFile: (name) => name === filename ? tree : undefined,
    getDefaultLibFileName: () => "", getCurrentDirectory: () => "", getDirectories: () => [],
    fileExists: (name) => name === filename,
    readFile: (name) => name === filename ? source : undefined,
    getCanonicalFileName: (name) => name, useCaseSensitiveFileNames: () => true, getNewLine: () => "\n",
    writeFile: () => { throw new Error("The arrow oracle cannot emit files"); },
  };
  const program = ts.createProgram([filename], {
    noLib: true, noResolve: true, allowJs: true, target: ts.ScriptTarget.Latest, jsx: ts.JsxEmit.Preserve,
  }, host);
  const diagnostics = program.getSyntacticDiagnostics(tree).map(({ code }) => code);
  const script = extname(filename) === ".cjs";
  const census = { arrows: 0, directIdentifierBindings: 0 };
  const pending = [{ node: tree, context: { ...nonFunctionContext, allowAwait: !script } }];
  while (pending.length) {
    const { node, context } = pending.pop();
    if (ts.isReturnStatement(node) && !context.inFunction) diagnostics.push("return_outside_function");
    const awaits = ts.isAwaitExpression(node) || (ts.isForOfStatement(node) && node.awaitModifier)
      || (ts.isVariableDeclarationList(node) && (node.flags & ts.NodeFlags.AwaitUsing) === ts.NodeFlags.AwaitUsing);
    if (awaits && !context.allowAwait) diagnostics.push("await_outside_async_context");
    if (ts.isYieldExpression(node) && !context.allowYield) diagnostics.push("yield_outside_generator");
    const exported = ts.getModifiers(node)?.some(({ kind }) => kind === ts.SyntaxKind.ExportKeyword) ?? false;
    const moduleDeclaration = ts.isImportDeclaration(node) || ts.isExportDeclaration(node) || ts.isExportAssignment(node) || exported;
    if (moduleDeclaration && (script || !ts.isSourceFile(node.parent))) diagnostics.push("module_declaration_outside_module_body");
    if (script && ts.isMetaProperty(node) && node.keywordToken === ts.SyntaxKind.ImportKeyword) diagnostics.push("import_meta_in_script");
    if (exported && ts.isVariableStatement(node) && (node.declarationList.flags & ts.NodeFlags.Using)) {
      diagnostics.push("exported_using_declaration");
    }
    if (ts.isArrowFunction(node)) {
      census.arrows++;
      const parent = node.parent;
      if (ts.isVariableDeclaration(parent) && parent.initializer === node && ts.isIdentifier(parent.name)
        && ts.isVariableDeclarationList(parent.parent) && declarationKind(ts, parent.parent)) {
        census.directIdentifierBindings++;
      }
    }
    ts.forEachChild(node, (child) => { pending.push({ node: child, context: childContext(ts, node, child, context) }); });
  }
  if (diagnostics.length) return refused(diagnostics);
  if (!script && hasImportBindingConflict(ts, tree)) return refused(["import_binding_conflict"]);
  return { status: "admitted", source, tree, arrowCensus: census };
}

/** Refuse the whole source before projecting any record. Parentheses are not unwrapped. */
export function projectModuleArrows(ts, filename, raw) {
  const admitted = admitJavaScript(ts, filename, raw);
  if (admitted.status !== "admitted") return admitted;
  const { source, tree, arrowCensus: census } = admitted;
  const offsets = new Map();
  const byte = (position) => {
    if (!offsets.has(position)) offsets.set(position, Buffer.byteLength(source.slice(0, position)));
    return offsets.get(position);
  };
  const span = (node) => [byte(node.getStart(tree)), byte(node.end)];
  const arrows = [];
  for (const statement of tree.statements) {
    if (!ts.isVariableStatement(statement)) continue;
    const kind = declarationKind(ts, statement.declarationList);
    if (!kind) continue;
    const exported = ts.getModifiers(statement)?.some(({ kind }) => kind === ts.SyntaxKind.ExportKeyword) ?? false;
    for (const { name, initializer } of statement.declarationList.declarations) {
      if (!ts.isIdentifier(name) || !initializer || !ts.isArrowFunction(initializer)) continue;
      arrows.push({
        kind, name: name.text, nameSpan: span(name), arrowSpan: span(initializer), bodySpan: span(initializer.body),
        async: ts.getModifiers(initializer)?.some(({ kind }) => kind === ts.SyntaxKind.AsyncKeyword) ?? false,
        exported,
      });
    }
  }
  return { status: "projected", arrows, census };
}
