// Independent TypeScript AST member witnesses for named and anonymous class expressions.
import { memberOccurrence } from "./collect_typescript_declaration_oracle.mjs";
import { projectModuleArrows } from "./collect_javascript_module_arrow_oracle.mjs";
import { byteOffsets } from "./compare_javascript_commonjs_requires.mjs";

// Coordinate conversion and accounting are shared mechanics, not AST extraction.
export function materializeExpressionMembers(source, expressions, { includeMethodAsync = false } = {}) {
  expressions.sort((a, b) => a.span[0] - b.span[0]);
  const ranges = new Set();
  const positions = [];
  for (const expression of expressions) {
    ranges.add(expression.span);
    if (expression.internalName) ranges.add(expression.internalName.span);
    for (const span of [...expression.staticBlocks, ...expression.otherMembers]) ranges.add(span);
    expression.members.sort((a, b) => a.start - b.start);
    for (const member of expression.members) positions.push(member.start, member.end, member.owner);
  }
  for (const span of ranges) positions.push(...span);
  const offsets = byteOffsets(source, positions);
  for (const expression of expressions) for (const member of expression.members) {
    member.name = source.slice(member.start, member.end);
    member.start = offsets.get(member.start);
    member.end = offsets.get(member.end);
    member.owner = offsets.get(member.owner);
  }
  for (const span of ranges) [span[0], span[1]] = [offsets.get(span[0]), offsets.get(span[1])];
  const census = {
    expressions: expressions.length, named: 0, members: 0, computedMembers: 0,
    staticMembers: 0, staticBlocks: 0, otherMembers: 0, zeroMemberExpressions: 0,
  };
  if (includeMethodAsync) Object.assign(census, { methods: 0, asyncMethods: 0 });
  for (const expression of expressions) {
    if (includeMethodAsync) {
      const methods = expression.members.filter(({ kind }) => kind === "method");
      census.methods += methods.length;
      census.asyncMethods += methods.filter((method) => method.async).length;
    }
    census.named += Number(expression.internalName !== null);
    census.members += expression.members.length;
    census.computedMembers += expression.members.filter((member) => member.computed).length;
    census.staticMembers += expression.members.filter((member) => member.static).length;
    census.staticBlocks += expression.staticBlocks.length;
    census.otherMembers += expression.otherMembers.length;
    census.zeroMemberExpressions += Number(expression.members.length === 0);
  }
  return { status: "projected", expressions, census };
}

export function projectClassExpressionMembers(ts, filename, raw, { includeMethodAsync = false } = {}) {
  const admitted = projectModuleArrows(ts, filename, raw);
  if (admitted.status !== "projected") return admitted;
  const source = raw.toString("utf8");
  const tree = ts.createSourceFile(filename, source, ts.ScriptTarget.Latest, true, ts.ScriptKind.JSX);
  const span = (node) => [node.getStart(tree), node.end];
  const expressions = [];
  const pending = [tree];
  while (pending.length) {
    const node = pending.pop();
    if (ts.isClassExpression(node)) {
      const owner = node.getStart(tree);
      const expression = {
        span: span(node), internalName: node.name ? { name: node.name.text, span: span(node.name) } : null,
        members: [], staticBlocks: [], otherMembers: [],
      };
      for (const member of node.members) {
        if (ts.isClassStaticBlockDeclaration(member)) expression.staticBlocks.push(span(member));
        // Empty semicolons are syntax separators, not authored member occurrences.
        else if (member.kind !== ts.SyntaxKind.SemicolonClassElement) {
          const fact = memberOccurrence(ts, member, tree, owner);
          if (fact) {
            if (includeMethodAsync && fact.kind === "method") {
              fact.async = ts.getModifiers(member)?.some(({ kind }) => kind === ts.SyntaxKind.AsyncKeyword) ?? false;
            }
            expression.members.push(fact);
          }
          else expression.otherMembers.push(span(member));
        }
      }
      expressions.push(expression);
    }
    ts.forEachChild(node, (child) => { pending.push(child); });
  }
  return materializeExpressionMembers(source, expressions, { includeMethodAsync });
}
