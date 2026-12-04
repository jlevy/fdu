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

/** Refuse the whole source before projecting any record. Parentheses are not unwrapped. */
export function projectModuleArrows(ts, filename, raw) {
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
  const pending = [{ node: tree, inFunction: false }];
  while (pending.length) {
    const { node, inFunction } = pending.pop();
    if (ts.isReturnStatement(node) && !inFunction) diagnostics.push("return_outside_function");
    if (script && (ts.isImportDeclaration(node) || ts.isExportDeclaration(node) || ts.isExportAssignment(node)
      || ts.getModifiers(node)?.some(({ kind }) => kind === ts.SyntaxKind.ExportKeyword)
      || (ts.isMetaProperty(node) && node.keywordToken === ts.SyntaxKind.ImportKeyword))) {
      diagnostics.push("module_syntax_in_script");
    }
    if (ts.isArrowFunction(node)) {
      census.arrows++;
      const parent = node.parent;
      if (ts.isVariableDeclaration(parent) && parent.initializer === node && ts.isIdentifier(parent.name)
        && ts.isVariableDeclarationList(parent.parent) && declarationKind(ts, parent.parent)) {
        census.directIdentifierBindings++;
      }
    }
    const nestedFunction = ts.isClassStaticBlockDeclaration(node) ? false : inFunction || ts.isFunctionLike(node);
    ts.forEachChild(node, (child) => { pending.push({ node: child, inFunction: nestedFunction }); });
  }
  if (diagnostics.length) return refused(diagnostics);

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
