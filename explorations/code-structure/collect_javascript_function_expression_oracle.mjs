// Written function expressions from TypeScript's AST; no binding resolution.
import assert from "node:assert/strict";
import { byteOffsets } from "./compare_javascript_commonjs_requires.mjs";
import { projectModuleArrows } from "./collect_javascript_module_arrow_oracle.mjs";

export function convertFunctionExpressionSpansToBytes(source, expressions) {
  const ranges = new Set();
  for (const { span, bodySpan, functionKeywordSpan, internalName, binding, owner } of expressions) {
    ranges.add(span); ranges.add(bodySpan); ranges.add(functionKeywordSpan);
    for (const anchor of [internalName, binding, owner]) if (anchor) ranges.add(anchor.span);
  }
  const offsets = byteOffsets(source, [...ranges].flat());
  for (const range of ranges) { range[0] = offsets.get(range[0]); range[1] = offsets.get(range[1]); }
}

export function projectFunctionExpressions(ts, filename, raw) {
  const admitted = projectModuleArrows(ts, filename, raw);
  if (admitted.status !== "projected") return admitted;
  const source = raw.toString("utf8");
  const tree = ts.createSourceFile(filename, source, ts.ScriptTarget.Latest, true, ts.ScriptKind.JSX);
  const span = (node) => [node.getStart(tree), node.end];
  const name = (node) => ({ name: node.text, span: span(node) });
  const expressions = [];
  let excludedMethodFunctions = 0, arrows = 0;
  const pending = [{ node: tree, owner: null }];
  while (pending.length) {
    const { node, owner } = pending.pop();
    let enclosing = owner;
    if ((ts.isFunctionDeclaration(node) || ts.isClassDeclaration(node)) && node.name) {
      enclosing = { kind: ts.isFunctionDeclaration(node) ? "function" : "class", ...name(node.name) };
    }
    if (ts.isArrowFunction(node)) arrows++;
    if (ts.isMethodDeclaration(node) || ts.isGetAccessorDeclaration(node)
      || ts.isSetAccessorDeclaration(node) || ts.isConstructorDeclaration(node)) excludedMethodFunctions++;
    if (ts.isFunctionExpression(node)) {
      // This direct token is independent of Oxc's AST header/comment anchors.
      const keyword = node.getChildren(tree).find(({ kind }) => kind === ts.SyntaxKind.FunctionKeyword);
      assert.ok(keyword, "Function expression must have a written function token");
      let binding = null;
      const parent = node.parent;
      if (ts.isVariableDeclaration(parent) && parent.initializer === node && ts.isIdentifier(parent.name)
        && ts.isVariableDeclarationList(parent.parent) && !(parent.parent.flags & ts.NodeFlags.Using)) {
        const flags = parent.parent.flags;
        binding = { kind: flags & ts.NodeFlags.Const ? "const" : flags & ts.NodeFlags.Let ? "let" : "var", ...name(parent.name) };
      }
      expressions.push({ span: span(node), bodySpan: span(node.body), functionKeywordSpan: span(keyword),
        async: ts.getModifiers(node)?.some(({ kind }) => kind === ts.SyntaxKind.AsyncKeyword) ?? false,
        generator: !!node.asteriskToken, internalName: node.name ? name(node.name) : null, binding, owner });
    }
    ts.forEachChild(node, (child) => { pending.push({ node: child, owner: enclosing }); });
  }
  expressions.sort((a, b) => a.span[0] - b.span[0]);
  convertFunctionExpressionSpansToBytes(source, expressions);
  return { status: "projected", expressions, census: {
    expressions: expressions.length,
    named: expressions.filter(({ internalName }) => internalName).length,
    async: expressions.filter((value) => value.async).length,
    generator: expressions.filter(({ generator }) => generator).length,
    asyncGenerator: expressions.filter((value) => value.async && value.generator).length,
    directIdentifierBindings: expressions.filter(({ binding }) => binding).length,
    withOwner: expressions.filter(({ owner }) => owner).length,
    excludedMethodFunctions, arrows,
  } };
}
