// TypeScript 5.9.3 syntactic-profile AST extraction, independent of the native visitor.
import { extname } from "node:path";
import { memberOccurrence, parseSource } from "./collect_typescript_declaration_oracle.mjs";
import { materializeExpressionMembers } from "./collect_javascript_class_expression_members_oracle.mjs";

export const plainTypeScriptExtensions = new Set([".ts", ".mts", ".cts"]);
// Dialect selection is explicit; the original plain-TypeScript cohort stays closed.
export const classExpressionSelectors = Object.freeze({
  plain: Object.freeze([".ts", ".mts", ".cts"]),
  tsx: Object.freeze([".tsx"]),
});
export function acceptsClassExpressionSource(filename, selector = "plain") {
  if (!Object.hasOwn(classExpressionSelectors, selector)) throw new Error("Unknown class-expression selector");
  return classExpressionSelectors[selector].includes(extname(filename));
}
export const classExpressionProfile = "typescript-5.9.3-syntactic/1";

export function projectTypeScriptClassExpressionMembers(ts, filename, raw, { selector = "plain" } = {}) {
  if (!acceptsClassExpressionSource(filename, selector)) return { status: "source_refused", reason: "source is outside the selected TypeScript dialect" };
  const { source, sourceFile: tree, diagnostics } = parseSource(ts, filename, raw);
  if (diagnostics.length) return { status: "source_refused", diagnostics };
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
            expression.members.push(fact);
          }
          else expression.otherMembers.push(span(member));
        }
      }
      expressions.push(expression);
    }
    ts.forEachChild(node, (child) => { pending.push(child); });
  }
  return materializeExpressionMembers(source, expressions);
}
