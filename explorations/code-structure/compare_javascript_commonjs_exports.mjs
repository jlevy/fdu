// Qualify authored writes in CommonJS wrapper syntax without loading modules.
import assert from "node:assert/strict";
import { isUtf8 } from "node:buffer";
import { extname, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { isDeepStrictEqual } from "node:util";
import { compileFunction } from "node:vm";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { mapCommonJsCorpus } from "./compare_javascript_commonjs_requires.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";

const nodeVersion = "v24.18.0";
const virtualFile = "/fdu-commonjs-exports.cjs";
const parameters = ["exports", "require", "module", "__filename", "__dirname"];
const header = `(function(${parameters.join(", ")}) {\n`;
const legacyLiteralDiagnostics = new Set([1121, 1487, 1488, 1489]);
const receivers = new Set(["module", "exports"]);
const outcome = (status) => ({ status });
const tally = (counts, key) => { counts[key] = (counts[key] ?? 0) + 1; };

function byteSpans(source) {
  const ascii = Buffer.byteLength(source) === source.length;
  const offsets = new Map();
  const byte = (position) => {
    const offset = position - header.length;
    assert.ok(offset >= 0 && offset <= source.length, "Export anchor left the original source");
    if (ascii) return offset;
    if (!offsets.has(offset)) offsets.set(offset, Buffer.byteLength(source.slice(0, offset)));
    return offsets.get(offset);
  };
  return (start, end) => [byte(start), byte(end)];
}

function classifyTarget(receiver, keys) {
  if (!receivers.has(receiver.name)) return null;
  if (!keys.length) return "wrapper_reassignment";
  if (receiver.name === "module" && keys[0].name !== "exports") {
    return keys[0].name === null ? "dynamic_wrapper_property" : null;
  }
  const property = receiver.name === "module" ? keys.slice(1) : keys;
  if (!property.length) return "module_replacement";
  if (property.length > 1) return "deep_export_property";
  return property[0].name === null ? "dynamic_export_property" : "named_export_property";
}

function writtenAssignment({ receiver, keys, direct, optional, operator, span, left, right }, target, projectValue) {
  const form = classifyTarget(receiver, keys);
  if (!form) return null;
  const written = { form, scope: direct ? "direct" : "embedded", operator, span, left, right, receiver, keys,
    ...(optional ? { optionalReceiver: true } : {}) };
  if (!direct) return { ...written, outcome: outcome("outside_direct_scope") };
  if (operator !== "=") return { ...written, outcome: outcome("non_simple_assignment") };
  if (optional) return { ...written, outcome: outcome("optional_receiver") };
  if (form !== "module_replacement" && form !== "named_export_property") return { ...written, outcome: outcome(form) };
  if (target === "annex_b_binding_unqualified") return { ...written, outcome: outcome(target) };
  if (target !== "wrapper_parameter") return { ...written, outcome: outcome("receiver_unavailable") };
  return { ...written, outcome: projectValue() };
}

function typeScriptChecker(ts, tree, text) {
  const host = {
    getSourceFile: (name) => name === virtualFile ? tree : undefined,
    getDefaultLibFileName: () => "",
    writeFile: () => { throw new Error("The CommonJS export oracle cannot emit files"); },
    getCurrentDirectory: () => "",
    getDirectories: () => [],
    fileExists: (name) => name === virtualFile,
    readFile: (name) => name === virtualFile ? text : undefined,
    getCanonicalFileName: (name) => name,
    useCaseSensitiveFileNames: () => true,
    getNewLine: () => "\n",
  };
  return ts.createProgram([virtualFile], { noLib: true, noResolve: true, allowJs: true, target: ts.ScriptTarget.Latest }, host)
    .getTypeChecker();
}

function tsNames(ts, binding, output) {
  if (ts.isIdentifier(binding)) output.push(binding);
  else for (const child of binding.elements) if (ts.isBindingElement(child)) tsNames(ts, child.name, output);
}

function tsNestedDeclarations(ts, tree, body) {
  let strict = false;
  for (const node of body.statements) {
    if (!ts.isExpressionStatement(node) || !ts.isStringLiteral(node.expression)) break;
    if (['"use strict"', "'use strict'"].includes(node.expression.getText(tree))) { strict = true; break; }
  }
  const annexB = new Set();
  const nestedVars = new Map();
  const pending = [...body.statements];
  while (pending.length) {
    const node = pending.pop();
    if (!strict && ts.isFunctionDeclaration(node) && node.parent !== body && node.name && !node.asteriskToken &&
      !node.modifiers?.some((modifier) => modifier.kind === ts.SyntaxKind.AsyncKeyword)) annexB.add(node.name.text);
    if (ts.isFunctionLike(node) || ts.isClassLike(node)) continue;
    if (ts.isVariableDeclarationList(node) && !(node.flags & ts.NodeFlags.BlockScoped) &&
      !(ts.isVariableStatement(node.parent) && node.parent.parent === body)) {
      const names = [];
      for (const declaration of node.declarations) tsNames(ts, declaration.name, names);
      for (const { text } of names) nestedVars.set(text, (nestedVars.get(text) ?? 0) + 1);
    }
    ts.forEachChild(node, (child) => { pending.push(child); });
  }
  return { annexB, nestedVars };
}

function typeScriptProjection(ts, text, span) {
  const tree = ts.createSourceFile(virtualFile, text, ts.ScriptTarget.Latest, true, ts.ScriptKind.JS);
  const [statement] = tree.statements;
  if (tree.parseDiagnostics.some(({ code }) => !legacyLiteralDiagnostics.has(code))) {
    return { status: "oracle_refused", diagnostics: tree.parseDiagnostics.map(({ code }) => code) };
  }
  assert.ok(tree.statements.length === 1 && ts.isExpressionStatement(statement) && ts.isParenthesizedExpression(statement.expression));
  const fn = statement.expression.expression;
  assert.ok(ts.isFunctionExpression(fn));
  const { annexB, nestedVars } = tsNestedDeclarations(ts, tree, fn.body);
  const checker = typeScriptChecker(ts, tree, text);
  // CommonJS property accesses can expose TypeScript's inferred export table
  // through getSymbolAtLocation. Resolve the authored identifier lexically.
  const binding = (name) => checker.resolveName(name.text, name, ts.SymbolFlags.Value, true);
  const wrapper = new Set(fn.parameters.map(({ name }) => binding(name)));
  assert.equal(wrapper.size, parameters.length);
  assert.ok(!wrapper.has(undefined));
  const range = (node) => span(node.getStart(tree), node.end);
  const unwrap = (node) => {
    while (ts.isParenthesizedExpression(node)) node = node.expression;
    return node;
  };
  const token = (node) => ({ name: node.text, span: range(node) });
  const key = (node, computed) => {
    const expression = unwrap(node);
    const name = ts.isStringLiteral(expression) ? expression.text : ts.isNumericLiteral(expression) ? String(Number(expression.text))
      : !computed && ts.isIdentifier(expression) ? expression.text : null;
    return { name, span: range(expression) };
  };
  const direct = new Set();
  const declarations = new Map();
  const wrapperDeclarations = [];
  function addName(name, kind) {
    const fact = { kind, ...token(name) };
    const occurrences = declarations.get(name.text) ?? [];
    occurrences.push(fact);
    declarations.set(name.text, occurrences);
    if (receivers.has(fact.name)) wrapperDeclarations.push(fact);
  }
  for (const node of fn.body.statements) {
    if (ts.isExpressionStatement(node)) direct.add(unwrap(node.expression));
    else if (ts.isVariableStatement(node)) {
      const names = [];
      for (const value of node.declarationList.declarations) tsNames(ts, value.name, names);
      for (const name of names) addName(name, "variable");
    } else if (node.name && (ts.isClassDeclaration(node) || ts.isFunctionDeclaration(node))) {
      addName(node.name, ts.isClassDeclaration(node) ? "class" : "function");
    }
  }
  function value(node) {
    const expression = unwrap(node);
    if (!ts.isIdentifier(expression)) return { status: "opaque_value", span: range(expression) };
    const name = token(expression);
    if (annexB.has(name.name)) return { status: "annex_b_binding_unqualified", ...name };
    const symbol = binding(expression);
    if (wrapper.has(symbol)) return { status: "wrapper_parameter_value", ...name };
    // The checker can omit var declarations when a function wins the symbol.
    // Count original statements and bindings before choosing a unique anchor.
    const local = declarations.get(name.name) ?? [];
    if (local.length + (nestedVars.get(name.name) ?? 0) > 1) return { status: "multiple_declarations", ...name };
    if (local.length) return { status: "linked", ...name, declaration: local[0] };
    return { status: nestedVars.has(name.name) ? "outside_direct_declaration" : "unavailable_declaration", ...name };
  }
  function objectMember(node) {
    const span = range(node);
    if (ts.isSpreadAssignment(node)) return { kind: "spread", span, key: null, value: null };
    const computed = ts.isComputedPropertyName(node.name);
    const memberKey = key(computed ? node.name.expression : node.name, computed);
    if (ts.isShorthandPropertyAssignment(node)) return { kind: "shorthand", span, key: memberKey, value: value(node.name) };
    if (ts.isPropertyAssignment(node)) {
      const kind = !computed && memberKey.name === "__proto__" ? "prototype_setter" : "property";
      return { kind, span, key: memberKey, value: value(node.initializer) };
    }
    const kind = ts.isGetAccessorDeclaration(node) ? "getter" : ts.isSetAccessorDeclaration(node) ? "setter" : "method";
    return { kind, span, key: memberKey, value: null };
  }
  const assignments = [];
  const pending = [fn.body];
  while (pending.length) {
    const node = pending.pop();
    ts.forEachChild(node, (child) => { pending.push(child); });
    if (!ts.isBinaryExpression(node) || node.operatorToken.kind < ts.SyntaxKind.FirstAssignment ||
      node.operatorToken.kind > ts.SyntaxKind.LastAssignment || ts.isAssignmentTarget(node)) continue;
    const keys = [];
    let optional = false;
    let lhs = unwrap(node.left);
    while (ts.isPropertyAccessExpression(lhs) || ts.isElementAccessExpression(lhs)) {
      optional ||= !!lhs.questionDotToken;
      if (ts.isPropertyAccessExpression(lhs)) keys.push(key(lhs.name, false));
      else keys.push(key(lhs.argumentExpression, true));
      lhs = unwrap(lhs.expression);
    }
    if (!ts.isIdentifier(lhs) || !receivers.has(lhs.text)) continue;
    const receiver = token(lhs);
    const target = annexB.has(lhs.text) ? "annex_b_binding_unqualified"
      : wrapper.has(binding(lhs)) ? "wrapper_parameter" : "unavailable";
    const assignment = writtenAssignment({
      receiver, keys: keys.reverse(), direct: direct.has(node), optional, operator: node.operatorToken.getText(tree),
      span: range(node), left: range(unwrap(node.left)), right: range(node.right),
    }, target, () => {
      const right = unwrap(node.right);
      if (ts.isObjectLiteralExpression(right)) return { status: "object_literal", members: right.properties.map(objectMember) };
      return value(right);
    });
    if (assignment) assignments.push(assignment);
  }
  assignments.sort((a, b) => a.span[0] - b.span[0] || a.span[1] - b.span[1]);
  return { status: "projected", assignments, wrapperDeclarations };
}

function oxcNames(binding, result) {
  switch (binding.type) {
    case "Identifier": result.push(binding); break;
    case "AssignmentPattern": oxcNames(binding.left, result); break;
    case "RestElement": oxcNames(binding.argument, result); break;
    case "ArrayPattern": for (const element of binding.elements) if (element) oxcNames(element, result); break;
    case "ObjectPattern": for (const item of binding.properties) oxcNames(item.type === "RestElement" ? item.argument : item.value, result); break;
    default: throw new Error(`Unexpected CommonJS binding pattern: ${binding.type}`);
  }
}

function oxcChildren(node, pending) {
  for (const field of Object.values(node)) {
    if (Array.isArray(field)) {
      for (const child of field) if (typeof child?.type === "string") pending.push(child);
    } else if (typeof field?.type === "string") pending.push(field);
  }
}

function oxcProjection(oxc, text, span) {
  const parsed = oxc.parseSync(virtualFile, text, { astType: "ts", sourceType: "script" });
  if (parsed.errors.length) return { status: "candidate_refused", diagnostics: parsed.errors };
  const [statement] = parsed.program.body;
  const unwrap = (node) => {
    while (node.type === "ParenthesizedExpression") node = node.expression;
    return node;
  };
  const fn = unwrap(statement.expression);
  assert.equal(fn.type, "FunctionExpression");
  const range = (node) => span(node.start, node.end);
  const token = (node) => ({ name: node.name, span: range(node) });
  const key = (node, computed) => {
    const expression = unwrap(node);
    const name = expression.type === "Literal" && (typeof expression.value === "string" || typeof expression.value === "number")
      ? String(expression.value) : !computed && expression.type === "Identifier" ? expression.name : null;
    return { name, span: range(expression) };
  };
  const direct = new Set();
  const directStatements = new Set(fn.body.body);
  const declarations = new Map();
  const wrapperDeclarations = [];
  function addName(name, kind) {
    const fact = { kind, ...token(name) };
    const occurrences = declarations.get(name.name) ?? [];
    occurrences.push(fact);
    declarations.set(name.name, occurrences);
    if (receivers.has(fact.name)) wrapperDeclarations.push(fact);
  }
  for (const node of fn.body.body) {
    if (node.type === "ExpressionStatement") direct.add(unwrap(node.expression));
    else if (node.type === "VariableDeclaration") {
      const names = [];
      for (const value of node.declarations) oxcNames(value.id, names);
      for (const name of names) addName(name, "variable");
    } else if (node.id && (node.type === "FunctionDeclaration" || node.type === "ClassDeclaration")) {
      addName(node.id, node.type === "FunctionDeclaration" ? "function" : "class");
    }
  }
  const strict = fn.body.body.some((node) => node.directive === "use strict");
  const annexB = new Set();
  const nestedVars = Object.create(null);
  const scope = [...fn.body.body];
  while (scope.length) {
    const node = scope.pop();
    if (!strict && node.type === "FunctionDeclaration" && !directStatements.has(node) && !node.generator && !node.async) {
      annexB.add(node.id.name);
    }
    if (["FunctionDeclaration", "FunctionExpression", "ArrowFunctionExpression", "ClassDeclaration", "ClassExpression"].includes(node.type)) continue;
    if (node.type === "VariableDeclaration") {
      if (node.kind === "var" && !directStatements.has(node)) {
        const names = [];
        for (const declaration of node.declarations) oxcNames(declaration.id, names);
        for (const name of names) tally(nestedVars, name.name);
      }
      continue;
    }
    oxcChildren(node, scope);
  }

  function value(node) {
    const expression = unwrap(node);
    if (expression.type !== "Identifier") return { status: "opaque_value", span: range(expression) };
    const name = token(expression);
    if (annexB.has(name.name)) return { status: "annex_b_binding_unqualified", ...name };
    if (parameters.includes(name.name)) return { status: "wrapper_parameter_value", ...name };
    const local = declarations.get(name.name) ?? [];
    if (local.length + (nestedVars[name.name] ?? 0) > 1) return { status: "multiple_declarations", ...name };
    if (local.length) return { status: "linked", ...name, declaration: local[0] };
    return { status: nestedVars[name.name] ? "outside_direct_declaration" : "unavailable_declaration", ...name };
  }
  function objectMember(node) {
    const span = range(node);
    if (node.type === "SpreadElement") return { kind: "spread", span, key: null, value: null };
    const memberKey = key(node.key, node.computed);
    if (node.shorthand) return { kind: "shorthand", span, key: memberKey, value: value(node.value) };
    if (node.kind === "get" || node.kind === "set" || node.method) {
      const kind = node.kind === "get" ? "getter" : node.kind === "set" ? "setter" : "method";
      return { kind, span, key: memberKey, value: null };
    }
    const kind = !node.computed && memberKey.name === "__proto__" ? "prototype_setter" : "property";
    return { kind, span, key: memberKey, value: value(node.value) };
  }
  const assignments = [];
  const pending = [fn.body];
  while (pending.length) {
    const node = pending.pop();
    oxcChildren(node, pending);
    if (node.type !== "AssignmentExpression") continue;
    const keys = [];
    let optional = false;
    let lhs = unwrap(node.left);
    while (lhs.type === "MemberExpression" || lhs.type === "ChainExpression") {
      if (lhs.type === "ChainExpression") lhs = unwrap(lhs.expression);
      else {
        optional ||= lhs.optional;
        keys.push(key(lhs.property, lhs.computed));
        lhs = unwrap(lhs.object);
      }
    }
    if (lhs.type !== "Identifier" || !receivers.has(lhs.name)) continue;
    // Node admission excludes conflicting lexical redeclarations. For direct
    // writes, also withhold receiver attribution on potential Annex B bindings.
    const target = annexB.has(lhs.name) ? "annex_b_binding_unqualified" : "wrapper_parameter";
    const assignment = writtenAssignment({
      receiver: token(lhs), keys: keys.reverse(), direct: direct.has(node), optional, operator: node.operator,
      span: range(node), left: range(unwrap(node.left)), right: range(node.right),
    }, target, () => {
      const right = unwrap(node.right);
      if (right.type === "ObjectExpression") return { status: "object_literal", members: right.properties.map(objectMember) };
      return value(right);
    });
    if (assignment) assignments.push(assignment);
  }
  assignments.sort((a, b) => a.span[0] - b.span[0] || a.span[1] - b.span[1]);
  return { status: "projected", assignments, wrapperDeclarations };
}

/** Gate admission with Node, then check independent TypeScript and Oxc projections. */
export function compareCommonJsExportSource(ts, oxc, path, raw) {
  if (![".js", ".cjs"].includes(extname(path)) || !isUtf8(raw)) {
    return { status: "source_refused", reason: "Expected UTF-8 CommonJS source" };
  }
  const source = raw.toString("utf8");
  try {
    compileFunction(source, parameters, { filename: path });
  } catch (error) {
    if (error instanceof SyntaxError) return { status: "source_refused", reason: error.message };
    throw error;
  }
  // A virtual header lets both parsers observe actual wrapper grammar and keeps
  // the original byte positions recoverable, including a leading hashbang.
  const body = source.startsWith("#!") ? "//" + source.slice(2) : source;
  const wrapped = header + body + "\n});";
  const span = byteSpans(source);
  const reference = typeScriptProjection(ts, wrapped, span);
  const candidate = oxcProjection(oxc, wrapped, span);
  if (reference.status !== "projected" || !isDeepStrictEqual(reference, candidate)) return { status: "disagreement", reference, candidate };
  return { ...candidate, status: "exact" };
}

function compareCorpus(ts, oxc, root, pin) {
  const { sourceManifestSha256, files } = mapCommonJsCorpus(root, pin, (path, raw) => compareCommonJsExportSource(ts, oxc, path, raw));
  const counts = () => Object.create(null);
  const summary = {
    files: files.length, exactFiles: 0, filesWithAssignments: 0, zeroAssignmentFiles: 0,
    assignments: 0, wrapperDeclarations: 0, objectMembers: 0,
    forms: counts(), outcomes: counts(), memberKinds: counts(), memberOutcomes: counts(), targetKinds: counts(), failures: counts(),
  };
  const recordTarget = (value) => { if (value?.declaration) tally(summary.targetKinds, value.declaration.kind); };
  for (const file of files) {
    if (file.status !== "exact") {
      tally(summary.failures, file.status);
      continue;
    }
    summary.exactFiles++;
    if (file.assignments.length) summary.filesWithAssignments++;
    else summary.zeroAssignmentFiles++;
    summary.wrapperDeclarations += file.wrapperDeclarations.length;
    for (const assignment of file.assignments) {
      summary.assignments++;
      tally(summary.forms, assignment.form);
      tally(summary.outcomes, assignment.outcome.status);
      recordTarget(assignment.outcome);
      for (const member of assignment.outcome.members ?? []) {
        summary.objectMembers++;
        tally(summary.memberKinds, member.kind);
        if (member.value) tally(summary.memberOutcomes, member.value.status);
        recordTarget(member.value);
      }
    }
  }
  return {
    schema: 1, projection: "javascript-commonjs-authored-export-assignments", sourceManifestSha256,
    oracle: { node: process.version, typescript: ts.version, oxc: "0.95.0" },
    scope: {
      occurrences: "written assignments rooted at module.exports or exports, plus assignments and direct declarations of the two wrapper parameter names",
      anchors: "direct simple exports with unique direct same-file function, class and variable identifiers; first-level object members kept as written",
      annexB: "ordinary sloppy nested statements with same-name function declarations leave potential wrapper-scope bindings unqualified",
      excluded: "embedded or non-simple assignments, optional receivers, dynamic or deeper keys, destructuring targets, spread expansion, update/delete expressions, mutation calls and aliases of the receiver",
      runtime: "authored syntax and lexical anchors only, with no runtime export-object identity or final export values",
      ranges: "half-open UTF-8 byte offsets in the original CommonJS file; left excludes enclosing target parentheses, span retains the assignment envelope",
    },
    summary, files,
  };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [typescript, oxc, root, pin, output, ...extra] = process.argv.slice(2);
  assert.ok(typescript && oxc && root && /^[a-f0-9]{64}$/u.test(pin) && output && !extra.length,
    "Usage: node compare_javascript_commonjs_exports.mjs TYPESCRIPT_DIR OXC_DIR SOURCE_ROOT SOURCE_SHA256 OUTPUT_JSON");
  assert.equal(process.version, nodeVersion, "Use the pinned CommonJS syntax oracle");
  const report = compareCorpus(loadTypeScript(typescript), await loadOxc(oxc), root, pin);
  writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n");
  console.log(JSON.stringify(report.summary, null, 2));
  if (!report.summary.assignments || !Object.keys(report.summary.targetKinds).length || report.summary.exactFiles !== report.summary.files) {
    process.exitCode = 1;
  }
}
