// Independent class-expression facts from TypeScript's syntax tree, without binding resolution.
import { projectModuleArrows } from "./collect_javascript_module_arrow_oracle.mjs";

export function projectClassExpressions(ts, filename, raw) {
  // Reuse the qualified JavaScript admission boundary, not its arrow facts. The
  // separate walk below keeps every class expression, including anonymous ones.
  const admitted = projectModuleArrows(ts, filename, raw);
  if (admitted.status !== "projected") return admitted;
  const source = raw.toString("utf8");
  const tree = ts.createSourceFile(filename, source, ts.ScriptTarget.Latest, true, ts.ScriptKind.JSX);
  const offsets = new Map();
  const byte = (position) => {
    if (!offsets.has(position)) offsets.set(position, Buffer.byteLength(source.slice(0, position)));
    return offsets.get(position);
  };
  const span = (node) => [byte(node.getStart(tree)), byte(node.end)];
  const name = (node) => ({ name: node.text, span: span(node) });
  const expressions = [];
  const pending = [{ node: tree, owner: null }];
  while (pending.length) {
    const { node, owner } = pending.pop();
    let enclosing = owner;
    if ((ts.isFunctionDeclaration(node) || ts.isClassDeclaration(node)) && node.name) {
      enclosing = { kind: ts.isFunctionDeclaration(node) ? "function" : "class", ...name(node.name) };
    }
    if (ts.isClassExpression(node)) {
      let binding = null;
      const parent = node.parent;
      if (ts.isVariableDeclaration(parent) && parent.initializer === node && ts.isIdentifier(parent.name)
        && ts.isVariableDeclarationList(parent.parent) && !(parent.parent.flags & ts.NodeFlags.Using)) {
        const flags = parent.parent.flags;
        const kind = flags & ts.NodeFlags.Const ? "const" : flags & ts.NodeFlags.Let ? "let" : "var";
        binding = { kind, ...name(parent.name) };
      }
      expressions.push({ span: span(node), internalName: node.name ? name(node.name) : null, binding, owner });
    }
    ts.forEachChild(node, (child) => { pending.push({ node: child, owner: enclosing }); });
  }
  expressions.sort((left, right) => left.span[0] - right.span[0]);
  const census = {
    expressions: expressions.length,
    named: expressions.filter(({ internalName }) => internalName).length,
    directIdentifierBindings: expressions.filter(({ binding }) => binding).length,
    withOwner: expressions.filter(({ owner }) => owner).length,
  };
  return { status: "projected", expressions, census };
}
