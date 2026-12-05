// Authored interface members only. The Oxc rehearsal never receives compiler facts.
import assert from "node:assert/strict";
import { isUtf8 } from "node:buffer";
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { basename, extname, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { isDeepStrictEqual } from "node:util";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { byteOffsets } from "./compare_javascript_commonjs_requires.mjs";
import { loadTypeScript, parseSource } from "./collect_typescript_declaration_oracle.mjs";
import { sourceFiles } from "./compare_typescript_alias_references.mjs";
import { loadOxc } from "./compare_typescript_heritage.mjs";

const extensions = new Set([".ts", ".tsx", ".mts", ".cts"]);
const memberKinds = ["property", "method", "call", "construct", "index"];
// A whole compiler source can produce thousands of records in one response.
const nativeMaxBuffer = 32 * 1024 * 1024;
const nativeTimeoutMs = 30_000;
const refused = (diagnostics, status = "native_rejected") => ({ status, diagnostics, interfaceMembers: [] });
const reject = (message, status) => refused([{ message }], status);

// Only coordinate conversion is shared. Selection, kinds, flags and ranges come
// independently from each frontend. No declaration or member names are resolved.
export function materializeInterfaceMemberRecords(source, records) {
  const positions = [];
  for (const record of records) {
    positions.push(record.owner, ...record.span);
    if (record.key) positions.push(...record.key.span);
    if (record.typeSpan) positions.push(...record.typeSpan);
  }
  const bytes = byteOffsets(source, positions);
  const span = (range) => range ? range.map((offset) => bytes.get(offset)) : null;
  return records.sort((left, right) => left.span[0] - right.span[0]).map((record) => ({
    ...record, owner: bytes.get(record.owner), span: span(record.span),
    key: record.key ? { ...record.key, span: span(record.key.span), raw: source.slice(...record.key.span) } : null,
    typeSpan: span(record.typeSpan),
  }));
}

/** Map the finite member shape without applying either profile's admission rules. */
export function typeScriptInterfaceMemberRecord(ts, sourceFile, declaration, member, index) {
  const kind = ts.isPropertySignature(member) ? "property" : ts.isMethodSignature(member) ? "method"
    : ts.isCallSignatureDeclaration(member) ? "call" : ts.isConstructSignatureDeclaration(member) ? "construct"
      : ts.isIndexSignatureDeclaration(member) ? "index" : null;
  if (!kind) return null;
  const computed = member.name && ts.isComputedPropertyName(member.name);
  const key = computed ? member.name.expression : member.name;
  const keyKind = !key ? null : computed ? "computed" : ts.isIdentifier(key) ? "identifier"
    : ts.isStringLiteral(key) ? "string" : ts.isNumericLiteral(key) ? "number" : null;
  if (key && !keyKind) return null;
  const range = (node) => node ? [node.getStart(sourceFile), node.end] : null;
  return {
    kind, owner: declaration.name.getStart(sourceFile), index, span: range(member),
    key: key ? { kind: keyKind, span: range(key) } : null,
    optional: !!member.questionToken,
    readonly: !!ts.getModifiers(member)?.some(({ kind }) => kind === ts.SyntaxKind.ReadonlyKeyword),
    typeSpan: range(member.type),
  };
}

function typeScriptIndexParameterGrammar(ts, member) {
  const { parameters } = member;
  if (parameters.length !== 1 || !member.type) return "An index signature requires one parameter and a type annotation";
  if (parameters.hasTrailingComma) return "An index signature cannot have a trailing parameter comma";
  const parameter = parameters[0];
  if (!ts.isIdentifier(parameter.name) || !parameter.type || parameter.questionToken || parameter.dotDotDotToken ||
    parameter.initializer || parameter.modifiers?.length) return "Unsupported index signature parameter syntax";
  return null;
}

function typeScriptClassIndexGrammar(ts, member) {
  if (ts.getDecorators(member)?.length) return parameterDecoratorError;
  // The native class-member path permits static before readonly. Interface and
  // type-literal member modifiers are checked in typeMemberGrammar.
  const kinds = (ts.getModifiers(member) ?? []).map(({ kind }) => kind);
  const { ReadonlyKeyword, StaticKeyword } = ts.SyntaxKind;
  const invalid = kinds.find((kind) => kind !== ReadonlyKeyword && kind !== StaticKeyword);
  if (invalid !== undefined) return `'${ts.tokenToString(invalid)}' modifier cannot appear on an index signature`;
  if (new Set(kinds).size !== kinds.length) return "An index signature modifier cannot be repeated";
  if (kinds[0] === ReadonlyKeyword && kinds[1] === StaticKeyword) {
    return "'static' modifier must precede 'readonly' modifier";
  }
  return typeScriptIndexParameterGrammar(ts, member);
}

// The compiler defers these written-grammar errors to its checker. Do not use
// semantic diagnostics: unresolved types and declaration merging are not errors
// in this projection. Apply these checks to type literals too, because Oxc's
// parser rejects a malformed nested type member before producing any file facts.
function typeMemberGrammar(ts, member) {
  const property = ts.isPropertySignature(member);
  const index = ts.isIndexSignatureDeclaration(member);
  const modifiers = ts.getModifiers(member) ?? [];
  if (modifiers.length > 1 || modifiers.some(({ kind }) => kind !== ts.SyntaxKind.ReadonlyKeyword || !(property || index))) {
    return "Only one readonly modifier on a property or index signature is supported";
  }
  if (ts.getDecorators(member)?.length || member.initializer || member.body) {
    return "A type member cannot have decorators, an initializer or an implementation";
  }
  const parameters = member.parameters ?? [];
  const hasThis = parameters.some(({ name }) => ts.isIdentifier(name) && name.text === "this");
  if (ts.isConstructSignatureDeclaration(member) && hasThis) return "A construct signature cannot have a this parameter";
  if ((ts.isGetAccessorDeclaration(member) || ts.isSetAccessorDeclaration(member)) && member.typeParameters?.length) {
    return "An accessor cannot have type parameters";
  }
  if (ts.isGetAccessorDeclaration(member) && parameters.length) return "A getter cannot have parameters";
  if (ts.isSetAccessorDeclaration(member)) {
    if (member.type) return "A setter cannot have a return annotation";
    if (hasThis || parameters.length !== 1 || parameters[0].questionToken || parameters[0].dotDotDotToken) {
      return "A setter requires one non-optional, non-rest parameter other than this";
    }
  }
  if (index) {
    const error = typeScriptIndexParameterGrammar(ts, member);
    if (error) return error;
  }
  for (const [index, parameter] of parameters.entries()) {
    if (parameter.modifiers?.length) return "A type member parameter cannot have modifiers or decorators";
    if (index !== 0 && ts.isIdentifier(parameter.name) && parameter.name.text === "this") {
      return "A this parameter must be first";
    }
    if (parameter.dotDotDotToken && (index !== parameters.length - 1 || parameter.questionToken || parameter.initializer)) {
      return "A rest parameter must be last and cannot be optional or initialized";
    }
  }
  return null;
}

function invalidIndexParameterType(ts, type) {
  if (!type) return false;
  // Oxc 0.159.0 checks only the outer type, including on class index signatures;
  // aliases, unions, templates and parentheses are not resolved or unwrapped.
  return ts.isLiteralTypeNode(type) || [
    ts.SyntaxKind.BigIntKeyword, ts.SyntaxKind.BooleanKeyword, ts.SyntaxKind.NeverKeyword,
    ts.SyntaxKind.ObjectKeyword, ts.SyntaxKind.VoidKeyword, ts.SyntaxKind.IntrinsicKeyword,
    ts.SyntaxKind.ThisType, ts.SyntaxKind.UndefinedKeyword, ts.SyntaxKind.UnknownKeyword,
  ].includes(type.kind);
}

const restParameterCommaError = "A rest parameter or binding pattern may not have a trailing comma";
const restParameterPropertyError = "A parameter property cannot be declared as a rest parameter";
const restParameterOptionalError = "A rest parameter cannot be optional";
const restParameterInitializerError = "A rest parameter cannot have an initializer";
const misplacedThisError = "Identifier expected. 'this' is a reserved word that cannot be used here";
const arrowThisError = "An arrow function cannot have a `this` parameter";

function parameterPropertyBindingGrammar(identifier, name) {
  if (!identifier) return "A parameter property may not be declared using a binding pattern";
  return name === "constructor" ? "'constructor' cannot be used as a parameter property name" : null;
}

const parameterDecoratorError = "Decorators are not valid here";

function typeScriptParameterGrammar(ts, node, parent, ambient) {
  const parameters = node.parameters;
  if (!parameters) return null;
  const indexSignature = ts.isIndexSignatureDeclaration(node);
  if (!ambient && parameters.hasTrailingComma && parameters.at(-1)?.dotDotDotToken) return restParameterCommaError;
  const classMethod = parent && ts.isClassLike(parent) && (ts.isMethodDeclaration(node) ||
    ts.isConstructorDeclaration(node) || ts.isGetAccessorDeclaration(node) || ts.isSetAccessorDeclaration(node));
  // TypeScript also uses ConstructorDeclaration for the ordinary static method
  // named constructor. Native parses its formals as method parameters.
  const constructor = classMethod && ts.isConstructorDeclaration(node) &&
    !(ts.getCombinedModifierFlags(node) & ts.ModifierFlags.Static);
  let optional = false;
  for (const [index, parameter] of parameters.entries()) {
    const decorated = ts.getDecorators(parameter)?.length;
    const modifiers = ts.getModifiers(parameter);
    if (decorated && !classMethod) return parameterDecoratorError;
    if (!indexSignature && typeScriptThisParameter(ts, parameter)) {
      if (index || decorated || modifiers?.length || parameter.dotDotDotToken ||
        parameter.questionToken || parameter.initializer) return misplacedThisError;
      if (ts.isArrowFunction(node)) return arrowThisError;
      continue;
    }
    if (modifiers?.length && parameter.dotDotDotToken) return restParameterPropertyError;
    if (modifiers?.length && !indexSignature) {
      const allowed = [ts.SyntaxKind.PublicKeyword, ts.SyntaxKind.PrivateKeyword, ts.SyntaxKind.ProtectedKeyword,
        ts.SyntaxKind.OverrideKeyword, ts.SyntaxKind.ReadonlyKeyword];
      const invalid = modifiers.find(({ kind }) => !constructor || !allowed.includes(kind));
      if (invalid) return `'${ts.tokenToString(invalid.kind)}' modifier cannot appear on a parameter`;
      const error = parameterPropertyBindingGrammar(ts.isIdentifier(parameter.name), parameter.name.text);
      if (error) return error;
    }
    if (parameter.dotDotDotToken) {
      if (parameter.questionToken) return restParameterOptionalError;
      if (parameter.initializer) return restParameterInitializerError;
      continue;
    }
    if (parameter.questionToken) {
      if (parameter.initializer) return "An optional parameter cannot have an initializer";
      optional = true;
    } else if (optional && !parameter.initializer) return "A required parameter cannot follow an optional parameter";
  }
  return null;
}

// Mirror the native SourceType filename rule for resource declarations. In
// particular a bare ".d.ts" is an ordinary source, while "theme.d.css.ts" is ambient.
function nativeDeclarationFile(filename) {
  const leaf = basename(filename);
  const extension = extname(leaf);
  if (extension === ".ts") return leaf.lastIndexOf(".d.") > 0;
  return (extension === ".mts" || extension === ".cts") && leaf.length > 6 && leaf.slice(0, -4).endsWith(".d");
}

const ambientStatementError = "Statements are not allowed in ambient contexts";
const ambientInitializerError = "Initializers are not allowed in ambient contexts";
const ambientImplementationError = "An implementation cannot be declared in ambient contexts";
const ambientGeneratorError = "Generators are not allowed in an ambient context";
const generatorOverloadError = "An overload signature cannot be declared as a generator";
const staticPrototypeError = "Classes may not have a static property named 'prototype'";
const readonlyMethodError = "'readonly' modifier can only appear on a property declaration or index signature";
const accessorMethodError = "'accessor' modifier can only appear on a property declaration";
const abstractPrivateNameError = "'abstract' modifier cannot be used with a private identifier";
const privateNameAccessibilityError = "An accessibility modifier cannot be used with a private identifier";
const namespaceStatementError = "Module import or export is not allowed in an internal namespace";
const typeOnlyAliasError = "A local import alias cannot use import type";
const redundantDeclareError = "A declare modifier cannot be used in an already ambient context";

function typeScriptNamespaceRefusal(ts, statement) {
  return ts.isExportAssignment(statement) || ts.isNamespaceExportDeclaration(statement) ||
    statement.modifiers?.some(({ kind }) => kind === ts.SyntaxKind.DefaultKeyword) ||
    (ts.isExportDeclaration(statement) && !!statement.moduleSpecifier) ||
    ts.isImportDeclaration(statement) ||
    (ts.isImportEqualsDeclaration(statement) && ts.isExternalModuleReference(statement.moduleReference));
}

// Oxc checks the ambient program and named namespace/module lists. A quoted
// external module or global augmentation has a different statement scope.
function typeScriptModuleStatements(ts, node, ambient) {
  const namespace = ts.isModuleDeclaration(node) && ts.isIdentifier(node.name) &&
    !(node.flags & ts.NodeFlags.GlobalAugmentation) && node.body && ts.isModuleBlock(node.body);
  const statements = namespace ? node.body.statements
    : ambient && ts.isSourceFile(node) ? node.statements : null;
  if (statements === null) return null;
  let directivePrologue = true;
  for (const statement of statements) {
    if (namespace && typeScriptNamespaceRefusal(ts, statement)) return namespaceStatementError;
    if (!ambient) continue;
    if (directivePrologue && ts.isExpressionStatement(statement) && ts.isStringLiteral(statement.expression)) continue;
    directivePrologue = false;
    if (!ts.isDeclarationStatement(statement) && !ts.isVariableStatement(statement)) return ambientStatementError;
  }
  return null;
}

function abstractModifierGrammar(staticMember, privateModifier, asyncModifier) {
  if (staticMember) return "'static' modifier cannot be used with 'abstract' modifier";
  if (privateModifier) return "'private' modifier cannot be used with 'abstract' modifier";
  return asyncModifier ? "'async' modifier cannot be used with 'abstract' modifier" : null;
}

function abstractModifierOrder(abstract, override, declare, accessor) {
  if (abstract < 0) return null;
  if (override >= 0 && override < abstract) return "'abstract' modifier must precede 'override' modifier";
  if (declare > abstract) return "'declare' modifier must precede 'abstract' modifier";
  if (accessor >= 0 && accessor < abstract) return "'abstract' modifier must precede 'accessor' modifier";
  return null;
}

function definiteAssignmentGrammar(initializer, typeAnnotation, forbidden) {
  if (initializer) return "Declarations with initializers cannot also have definite assignment assertions";
  if (!typeAnnotation) return "Declarations with definite assignment assertions must also have type annotations";
  return forbidden ? "A definite assignment assertion '!' is not permitted in this context" : null;
}

function methodAccessorGrammar({ getter, typeParameters, parameterCount, rest, returnType, optional, initializer }) {
  if (typeParameters) return "An accessor cannot have type parameters";
  if (getter) return parameterCount ? "A 'get' accessor must not have any formal parameters" : null;
  if (parameterCount !== 1) return "A 'set' accessor must have exactly one parameter";
  if (rest) return "A 'set' accessor cannot have rest parameter";
  if (returnType) return "A 'set' accessor cannot have a return type annotation";
  if (optional) return "A 'set' accessor cannot have an optional parameter";
  return initializer ? "A 'set' accessor cannot have an initializer" : null;
}

function typeScriptThisParameter(ts, parameter) {
  return parameter && ts.isIdentifier(parameter.name) && parameter.name.text === "this";
}

function typeScriptMethodAccessorGrammar(ts, node, getter) {
  const firstFormal = typeScriptThisParameter(ts, node.parameters[0]) ? 1 : 0;
  const first = node.parameters[firstFormal];
  return methodAccessorGrammar({
    getter, typeParameters: node.typeParameters?.length, parameterCount: node.parameters.length - firstFormal,
    rest: first?.dotDotDotToken, returnType: node.type, optional: first?.questionToken, initializer: first?.initializer,
  });
}

function constructorNameGrammar({ accessor, async, generator, abstract, typeParameters }) {
  if (accessor) return "Constructor can't have get/set modifier";
  if (async) return "Constructor can't be an async method";
  if (generator) return "Constructor can't be a generator";
  if (abstract) return "'abstract' modifier can only appear on a class, method, or property declaration";
  return typeParameters ? "Type parameters cannot appear on a constructor declaration" : null;
}

function constructorDeclarationGrammar(declared, thisParameter, returnType) {
  if (declared) return "'declare' modifier cannot appear on a constructor declaration";
  if (thisParameter) return "A constructor cannot have a `this` parameter";
  return returnType ? "Type annotation cannot appear on a constructor declaration" : null;
}

function typeScriptClassMemberGrammar(ts, node, ambient) {
  const field = ts.isPropertyDeclaration(node);
  const getter = ts.isGetAccessorDeclaration(node);
  const accessor = getter || ts.isSetAccessorDeclaration(node);
  const methodSyntax = ts.isMethodDeclaration(node) || accessor;
  const constructorSyntax = ts.isConstructorDeclaration(node);
  if (!field && !methodSyntax && !constructorSyntax) return null;
  const flags = ts.getCombinedModifierFlags(node);
  const staticMember = flags & ts.ModifierFlags.Static;
  const constructor = constructorSyntax && !staticMember;
  const method = !field && !constructor;
  const abstract = flags & ts.ModifierFlags.Abstract;
  const autoAccessor = field && (flags & ts.ModifierFlags.Accessor);
  if (!field && !accessor && (flags & ts.ModifierFlags.Readonly)) return readonlyMethodError;
  if (!field && (flags & ts.ModifierFlags.Accessor)) return accessorMethodError;
  if (abstract) {
    const error = abstractModifierGrammar(staticMember, flags & ts.ModifierFlags.Private, flags & ts.ModifierFlags.Async);
    if (error) return error;
    if (flags & (ts.ModifierFlags.Override | ts.ModifierFlags.Ambient | ts.ModifierFlags.Accessor)) {
      const modifiers = (ts.getModifiers(node) ?? []).map(({ kind }) => kind);
      const orderError = abstractModifierOrder(modifiers.indexOf(ts.SyntaxKind.AbstractKeyword),
        modifiers.indexOf(ts.SyntaxKind.OverrideKeyword), modifiers.indexOf(ts.SyntaxKind.DeclareKeyword),
        modifiers.indexOf(ts.SyntaxKind.AccessorKeyword));
      if (orderError) return orderError;
    }
  }
  if (node.name && ts.isPrivateIdentifier(node.name)) {
    if (flags & (ts.ModifierFlags.Public | ts.ModifierFlags.Protected | ts.ModifierFlags.Private)) {
      return privateNameAccessibilityError;
    }
    if (abstract && !autoAccessor) return abstractPrivateNameError;
  }
  if ((flags & ts.ModifierFlags.Ambient) && (autoAccessor || method)) {
    return autoAccessor ? "'accessor' modifier cannot be used with 'declare' modifier"
      : "'declare' modifier cannot be used on a method or accessor";
  }
  const directName = node.name && (ts.isIdentifier(node.name) || ts.isStringLiteral(node.name)) ? node.name.text : null;
  if (!ambient && staticMember && !autoAccessor && directName === "prototype") return staticPrototypeError;
  // A quoted name followed by type parameters can be parsed as a method.
  // The native parser still applies the constructor-name restrictions there.
  if (!field && !staticMember && (constructor || directName === "constructor")) {
    const error = constructorNameGrammar({
      accessor, async: flags & ts.ModifierFlags.Async, generator: node.asteriskToken,
      abstract, typeParameters: node.typeParameters?.length,
    }) ?? (constructor ? constructorDeclarationGrammar(flags & ts.ModifierFlags.Ambient,
      typeScriptThisParameter(ts, node.parameters[0]), node.type) : null);
    if (error) return error;
  }
  if (field) {
    if (autoAccessor && node.questionToken) return "An 'accessor' property cannot be declared optional";
    if (!autoAccessor && node.initializer) {
      if (abstract) return "An abstract property cannot have an initializer";
      if (ambient && (!(flags & ts.ModifierFlags.Readonly) || node.type)) return ambientInitializerError;
    }
    if (node.exclamationToken) {
      return definiteAssignmentGrammar(node.initializer, node.type, ambient || staticMember || abstract);
    }
  } else if (node.body) {
    if (ambient) return ambientImplementationError;
    if (method && abstract) return "An abstract method or accessor cannot have an implementation";
  }
  return accessor ? typeScriptMethodAccessorGrammar(ts, node, getter) : null;
}

// These declaration grammar errors are deferred by the compiler. In particular,
// `declare @dec class` is recovered as two statements without a parse diagnostic.
function typeScriptDeclarationGrammar(ts, sourceFile, node, parent, ambient, declareIndex) {
  // The native function parser checks declaration bodies before generators.
  // The class parser checks method bodies after the function parser returns.
  if (ambient && node.body && ts.isFunctionDeclaration(node)) return ambientImplementationError;
  if (node.asteriskToken &&
    (ts.isFunctionDeclaration(node) || ts.isFunctionExpression(node) || ts.isMethodDeclaration(node))) {
    if (ambient) return ambientGeneratorError;
    if (!node.body) return generatorOverloadError;
  }
  if (parent && ts.isClassLike(parent)) {
    const error = ts.isIndexSignatureDeclaration(node) ? typeScriptClassIndexGrammar(ts, node)
      : typeScriptClassMemberGrammar(ts, node, ambient);
    if (error) return error;
  }
  if (parent && ts.isObjectLiteralExpression(parent) && (ts.isGetAccessorDeclaration(node) || ts.isSetAccessorDeclaration(node))) {
    const error = typeScriptMethodAccessorGrammar(ts, node, ts.isGetAccessorDeclaration(node));
    if (error) return error;
  }
  if (ts.isImportEqualsDeclaration(node) && node.isTypeOnly &&
      !ts.isExternalModuleReference(node.moduleReference)) return typeOnlyAliasError;
  if (ts.isModuleDeclaration(node) && ts.isStringLiteral(node.name) && !ambient) {
    return "Only ambient modules can use quoted names";
  }
  const modifiers = node.modifiers;
  if (declareIndex >= 0 && (modifiers.findIndex(({ kind }) => kind === ts.SyntaxKind.ExportKeyword) > declareIndex ||
    ts.isExportDeclaration(node) || ts.isExportAssignment(node) || ts.isNamespaceExportDeclaration(node))) {
    // In these export statement kinds the keyword is implicit in the AST.
    return "The export modifier must precede the declare modifier";
  }
  if (ts.isClassDeclaration(node)) {
    const abstractIndex = modifiers?.findIndex(({ kind }) => kind === ts.SyntaxKind.AbstractKeyword) ?? -1;
    if (declareIndex >= 0 && abstractIndex >= 0 && declareIndex > abstractIndex) {
      return "The declare modifier must precede the abstract modifier";
    }
    if (declareIndex >= 0 && modifiers.some(({ kind }) => kind === ts.SyntaxKind.DefaultKeyword)) {
      return "An export default class cannot have a declare modifier";
    }
  }
  const statements = node.statements ?? [];
  for (let index = 1; index < statements.length; index++) {
    const previous = statements[index - 1], next = statements[index];
    if (ts.isExpressionStatement(previous) && ts.isClassDeclaration(next) &&
      next.modifiers?.some(ts.isDecorator) && sourceFile.text[previous.end - 1] !== ";" &&
      !/[\r\n\u2028\u2029]/u.test(sourceFile.text.slice(previous.end, next.getStart(sourceFile)))) {
      return "An expression before a decorated class requires a statement separator";
    }
  }
  return typeScriptModuleStatements(ts, node, ambient);
}

// The compiler can expose an empty declaration list or a missing initializer
// only to its checker. Recognize these grammar errors without resolving names.
function typeScriptVariableGrammar(ts, sourceFile, node, ambient, awaitAllowed) {
  const forEach = ts.isForInStatement(node) || ts.isForOfStatement(node);
  const list = ts.isVariableStatement(node) ? node.declarationList
    : (ts.isForStatement(node) || forEach) ? node.initializer : undefined;
  if (!list || !ts.isVariableDeclarationList(list)) return null;
  if (!list.declarations.length) {
    // The compiler can represent a contextual `let` expression as an empty
    // declaration list in a classic for initializer or for-in left side.
    if ((ts.isForStatement(node) || ts.isForInStatement(node)) && list.getText(sourceFile) === "let") {
      return null;
    }
    return "A variable declaration list cannot be empty";
  }
  const using = list.flags & ts.NodeFlags.Using;
  if (using && ambient) return "A using declaration is not allowed in an ambient context";
  if (using && (list.flags & ts.NodeFlags.AwaitUsing) === ts.NodeFlags.AwaitUsing && !awaitAllowed) {
    return "An await using declaration is not allowed in this parser context";
  }
  if (ts.isForInStatement(node) && using) {
    return "A for-in left side cannot declare a using binding";
  }
  const constant = list.flags & ts.NodeFlags.Const;
  // The compiler flags bare .d.ts as ambient. Use the native filename and
  // declaration contexts already computed while walking this same source.
  if (ambient && list.declarations.some((declaration) => declaration.initializer && (!constant || declaration.type))) {
    return ambientInitializerError;
  }
  const requiresInitializer = using || constant;
  for (const declaration of list.declarations) {
    if (declaration.exclamationToken) {
      const error = definiteAssignmentGrammar(declaration.initializer, declaration.type, ambient);
      if (error) return error;
    }
    if (ambient || forEach || declaration.initializer) continue;
    if (!ts.isIdentifier(declaration.name)) return "A destructuring declaration requires an initializer";
    if (requiresInitializer) return "A const or using declaration requires an initializer";
  }
  return null;
}

function typeScriptVariance(ts, node) {
  if (ts.isClassDeclaration(node) || ts.isClassExpression(node) || ts.isInterfaceDeclaration(node) ||
    ts.isTypeAliasDeclaration(node)) return null;
  if (node.typeParameters?.some((parameter) => parameter.modifiers?.some(({ kind }) =>
    kind === ts.SyntaxKind.InKeyword || kind === ts.SyntaxKind.OutKeyword))) {
    return "Variance modifiers require a class, interface or type alias type parameter";
  }
  return null;
}

function oxcUsingDeclaration(node) {
  return node?.type === "VariableDeclaration" && (node.kind === "using" || node.kind === "await using");
}

// ESTree names for the native Statement::is_declaration and
// Statement::is_module_declaration cases that may appear in a file or module body.
const ambientDeclarationKinds = new Set([
  "VariableDeclaration", "FunctionDeclaration", "TSDeclareFunction", "ClassDeclaration",
  "TSTypeAliasDeclaration", "TSInterfaceDeclaration", "TSEnumDeclaration", "TSModuleDeclaration",
  "TSImportEqualsDeclaration", "ImportDeclaration", "ExportAllDeclaration", "ExportDefaultDeclaration",
  "ExportNamedDeclaration", "TSExportAssignment", "TSNamespaceExportDeclaration",
]);

function oxcNamespaceRefusal(statement) {
  if (statement.type === "ExportNamedDeclaration") {
    return !!statement.source || (statement.declaration?.type === "TSImportEqualsDeclaration" &&
      statement.declaration.moduleReference.type === "TSExternalModuleReference");
  }
  if (statement.type === "TSImportEqualsDeclaration") {
    return statement.moduleReference.type === "TSExternalModuleReference";
  }
  return statement.type === "ExportDefaultDeclaration" || statement.type === "TSExportAssignment" ||
    statement.type === "ExportAllDeclaration" || statement.type === "TSNamespaceExportDeclaration" ||
    statement.type === "ImportDeclaration";
}

// Parser comments are ordered and disjoint.
function firstOxcCommentAfter(comments, offset) {
  let first = 0, last = comments.length;
  while (first < last) {
    const middle = first + Math.floor((last - first) / 2);
    if (comments[middle].end <= offset) first = middle + 1;
    else last = middle;
  }
  return first;
}

function oxcSourceWithoutComments(source, comments, start, end) {
  let text = "", cursor = start;
  for (let index = firstOxcCommentAfter(comments, start); index < comments.length; index++) {
    const comment = comments[index];
    if (comment.start >= end) break;
    text += source.slice(cursor, comment.start) + " ";
    cursor = comment.end;
  }
  return text + source.slice(cursor, end);
}

function oxcClassElementModifiers(node, source, comments) {
  const start = node.decorators.at(-1)?.end ?? node.start;
  // The parsed key and decorators bound the region containing modifier tokens.
  if (start >= node.key.start) return [];
  return oxcSourceWithoutComments(source, comments, start, node.key.start).match(/[a-z]+/gu) ?? [];
}

function nextOxcSourceCharacter(source, comments, offset) {
  const whitespace = /\s*/uy;
  for (let index = firstOxcCommentAfter(comments, offset); ; index++) {
    whitespace.lastIndex = offset;
    whitespace.test(source);
    const token = whitespace.lastIndex;
    if (comments[index]?.start !== token) return source[token];
    offset = comments[index].end;
  }
}

// Oxc 0.95.0 admits these forms, while the native 0.159.0 projection refuses
// them. Keep that explicit as a projection gate after parsing, not a parser claim.
function oxcNativeGrammar(node, parent, source, comments, ambient, awaitAllowed) {
  const namespace = node.type === "TSModuleBlock" && parent?.type === "TSModuleDeclaration" &&
    parent.kind !== "global" && parent.id.type !== "Literal";
  if (namespace && node.body.some(oxcNamespaceRefusal)) return namespaceStatementError;
  if (ambient && (node.type === "Program" || namespace) && node.body.some((statement) =>
    typeof statement.directive !== "string" && !ambientDeclarationKinds.has(statement.type))) {
    return ambientStatementError;
  }
  const forEachBinding = (parent?.type === "ForInStatement" || parent?.type === "ForOfStatement") &&
    parent.left === node;
  if (node.type === "TSImportEqualsDeclaration" && node.importKind === "type" &&
      node.moduleReference.type !== "TSExternalModuleReference") return typeOnlyAliasError;
  if (node.type === "VariableDeclaration") {
    if (ambient) {
      if (oxcUsingDeclaration(node)) return "A using declaration is not allowed in an ambient context";
      if (node.declarations.some(({ id, init }) => init && (node.kind !== "const" || id.typeAnnotation))) {
        return ambientInitializerError;
      }
    }
    for (const { id, init, definite } of node.declarations) {
      if (definite) {
        const error = definiteAssignmentGrammar(init, id.typeAnnotation, ambient);
        if (error) return error;
      }
      if (ambient || forEachBinding || init) continue;
      if (id.type !== "Identifier") return "A destructuring declaration requires an initializer";
      if (node.kind === "const") return "A const declaration requires an initializer";
    }
  }
  const classMethod = node.type === "MethodDefinition" || node.type === "TSAbstractMethodDefinition";
  const field = node.type === "PropertyDefinition" || node.type === "TSAbstractPropertyDefinition";
  const autoAccessor = node.type === "AccessorProperty" || node.type === "TSAbstractAccessorProperty";
  const abstract = node.type === "TSAbstractMethodDefinition" || node.type === "TSAbstractPropertyDefinition" ||
    node.type === "TSAbstractAccessorProperty";
  // The older ESTree method nodes omit several written modifiers.
  const methodModifiers = classMethod ? oxcClassElementModifiers(node, source, comments) : [];
  if (methodModifiers.includes("accessor")) return accessorMethodError;
  if (abstract) {
    const modifiers = classMethod ? methodModifiers : oxcClassElementModifiers(node, source, comments);
    // The older ESTree field nodes omit `async` from their modifiers.
    const asyncModifier = classMethod ? node.value.async : modifiers.includes("async");
    const error = abstractModifierGrammar(node.static, node.accessibility === "private", asyncModifier) ??
      abstractModifierOrder(modifiers.indexOf("abstract"), modifiers.indexOf("override"),
        modifiers.indexOf("declare"), modifiers.indexOf("accessor"));
    if (error) return error;
  }
  if ((classMethod || field || autoAccessor) && node.key.type === "PrivateIdentifier") {
    if (node.accessibility) return privateNameAccessibilityError;
    if (abstract && !autoAccessor) return abstractPrivateNameError;
  }
  if (ambient && (node.type === "FunctionDeclaration" || node.type === "TSDeclareFunction") && node.body) {
    return ambientImplementationError;
  }
  const functionNode = classMethod ? node.value : node;
  if (classMethod && node.kind === "constructor" && methodModifiers.includes("readonly")) return readonlyMethodError;
  if (functionNode.generator) {
    if (ambient) return ambientGeneratorError;
    if (!functionNode.body) return generatorOverloadError;
  }
  const accessor = (classMethod || node.type === "Property") && (node.kind === "get" || node.kind === "set");
  const directName = (field || classMethod) && !node.computed &&
    (node.key.type === "Identifier" ? node.key.name : node.key.type === "Literal" && node.key.value);
  if (!ambient && node.static && directName === "prototype") return staticPrototypeError;
  if (classMethod && !node.static && directName === "constructor") {
    const error = constructorNameGrammar({
      accessor, async: functionNode.async, generator: functionNode.generator, abstract,
      typeParameters: functionNode.typeParameters?.params.length,
    });
    if (error) return error;
    if (node.kind === "constructor") {
      const first = functionNode.params[0];
      const thisParameter = first?.type === "Identifier" && first.name === "this";
      const declarationError = constructorDeclarationGrammar(methodModifiers.includes("declare"), thisParameter,
        functionNode.returnType);
      if (declarationError) return declarationError;
    }
  }
  if (ambient && classMethod && node.value.body) return ambientImplementationError;
  if (accessor) {
    const { params, typeParameters, returnType } = node.value;
    const firstFormal = params[0]?.type === "Identifier" && params[0].name === "this" ? 1 : 0;
    const first = params[firstFormal];
    const error = methodAccessorGrammar({
      getter: node.kind === "get", typeParameters: typeParameters?.params.length,
      parameterCount: params.length - firstFormal, rest: first?.type === "RestElement",
      returnType, optional: first?.optional, initializer: first?.type === "AssignmentPattern",
    });
    if (error) return error;
  }
  if (autoAccessor && node.optional) return "An 'accessor' property cannot be declared optional";
  if (field && ambient && node.value && (!node.readonly || node.typeAnnotation)) return ambientInitializerError;
  if ((field || autoAccessor) && node.definite && !(autoAccessor && node.declare)) {
    const error = definiteAssignmentGrammar(node.value, node.typeAnnotation, ambient || node.static || abstract);
    if (error) return error;
  }
  if (node.type === "VariableDeclaration" && node.kind === "await using" && !awaitAllowed) {
    return "An await using declaration is not allowed in this parser context";
  }
  if (node.type === "TSModuleDeclaration" && node.id.type === "Literal" && typeof node.id.value === "string" && !ambient) {
    return "Only ambient modules can use quoted names";
  }
  if (node.type === "ClassDeclaration" && node.abstract && node.declare) {
    // ESTree keeps the modifier flags but drops their order. Read only the
    // parsed header after all decorators, excluding frontend-owned comments.
    const start = node.decorators.at(-1)?.end ?? node.start;
    // Declaration syntax can omit its name, including on an ambient class.
    const end = node.id?.start ?? node.typeParameters?.start ?? node.superClass?.start ??
      node.implements?.[0]?.start ?? node.body.start;
    const header = oxcSourceWithoutComments(source, comments, start, end);
    const modifierHeader = /^\s*(?:(?:export|default|abstract|declare)\s+)*class\b/u.exec(header)?.[0] ?? "";
    if (/\babstract\s+declare\b/u.test(modifierHeader)) return "The declare modifier must precede the abstract modifier";
  }
  if (node.type === "ForStatement" && oxcUsingDeclaration(node.init) &&
    node.init.declarations.some((declaration) => !declaration.init)) {
    return "A using declaration requires an initializer";
  }
  if (!["ClassDeclaration", "ClassExpression", "TSInterfaceDeclaration", "TSTypeAliasDeclaration"].includes(node.type) &&
    node.typeParameters?.params.some((parameter) => parameter.in || parameter.out)) {
    return "Variance modifiers require a class, interface or type alias type parameter";
  }
  const members = node.type === "TSInterfaceBody" ? node.body : node.type === "TSTypeLiteral" ? node.members : [];
  for (let index = 1; index < members.length; index++) {
    const property = members[index - 1], accessor = members[index];
    // Oxc can split `readonly\nget/set` into two signatures. A bare identifier
    // has exactly its key's span; explicit separators, types and ? extend it.
    // The parsed name also covers escaped spellings without treating strings as modifiers.
    if (property.type === "TSPropertySignature" && property.key.type === "Identifier" && property.key.name === "readonly" &&
      property.start === property.key.start && property.end === property.key.end &&
      accessor.type === "TSMethodSignature" && accessor.kind !== "method") {
      return "A bare readonly property before an accessor requires an explicit separator";
    }
  }
  const lastParameter = node.params?.at(-1);
  // ESTree omits the trailing comma. Begin at the parsed rest parameter's end.
  if (!ambient && lastParameter?.type === "RestElement" &&
    nextOxcSourceCharacter(source, comments, lastParameter.end) === ",") return restParameterCommaError;
  let optional = false;
  for (const [index, parameter] of (node.params ?? []).entries()) {
    const property = parameter.type === "TSParameterProperty";
    const binding = property ? parameter.parameter : parameter;
    if (binding.type === "RestElement") {
      if (property) return restParameterPropertyError;
      if (binding.optional || binding.argument.optional) return restParameterOptionalError;
      if (binding.argument.type === "AssignmentPattern" || binding.value) return restParameterInitializerError;
      continue;
    }
    const initialized = binding.type === "AssignmentPattern";
    const pattern = initialized ? binding.left : binding;
    if (pattern.type === "Identifier" && pattern.name === "this") {
      if (index || property || pattern.decorators?.length || pattern.optional || initialized) return misplacedThisError;
      if (node.type === "ArrowFunctionExpression") return arrowThisError;
      continue;
    }
    if (property) {
      if (parent?.kind !== "constructor" || parent.static ||
        (parent.type !== "MethodDefinition" && parent.type !== "TSAbstractMethodDefinition")) {
        return "A parameter property requires a constructor";
      }
      const error = parameterPropertyBindingGrammar(pattern.type === "Identifier", pattern.name);
      if (error) return error;
    }
    const isOptional = pattern.optional;
    if (isOptional) {
      if (initialized) return "An optional parameter cannot have an initializer";
      optional = true;
    } else if (optional && !initialized) return "A required parameter cannot follow an optional parameter";
  }
  if (node.type === "TSIndexSignature") {
    const type = node.parameters[0]?.typeAnnotation?.typeAnnotation?.type;
    if (["TSLiteralType", "TSBigIntKeyword", "TSBooleanKeyword", "TSNeverKeyword", "TSNullKeyword",
      "TSObjectKeyword", "TSVoidKeyword", "TSIntrinsicKeyword", "TSThisType", "TSUndefinedKeyword",
      "TSUnknownKeyword"].includes(type)) return "Unsupported literal or keyword index parameter type";
  }
  if (node.type === "TSMethodSignature" && node.kind !== "method") {
    // Both Oxc versions drop accessor modifiers, but the member span retains
    // their first token. Testing there cannot match comments or accessor keys.
    if (source.startsWith("readonly", node.start)) return "An accessor cannot have a readonly modifier";
    if (node.kind === "get" && node.params.length) return "A getter cannot have parameters";
    if (node.kind === "set" && (node.params.length !== 1 || node.params[0].optional ||
      node.params[0].type === "RestElement" || node.params[0].name === "this")) {
      return "A setter requires one non-optional, non-rest parameter other than this";
    }
  }
  return null;
}

/**
 * Independently collect immediate members of every named interface declaration.
 * Owner is its identifier start; index is the written member ordinal. The member
 * envelope includes a written delimiter. Keys preserve spelling (computed keys
 * exclude brackets and edge trivia); typeSpan excludes the colon. Call, construct
 * and index signatures have null keys. Overloads and merged declarations remain
 * separate occurrences. Type-literal/class members and inherited or inferred
 * members are not projected. Direct interface accessors refuse the whole result.
 */
export function projectTypeScriptInterfaceMembers(ts, filename, raw) {
  assert.ok(Buffer.isBuffer(raw), "Pass original UTF-8 bytes");
  if (!extensions.has(extname(filename))) return reject("Interface member projection requires TypeScript");
  const { source, sourceFile, diagnostics } = parseSource(ts, filename, raw);
  if (diagnostics.length) return refused(diagnostics);
  const pending = [[sourceFile, nativeDeclarationFile(filename), extname(filename) !== ".cts"]];
  const records = [];
  let unsupported = false;
  while (pending.length) {
    const [node, enclosingAmbient, enclosingAwait, parent] = pending.pop();
    const declareIndex = node.modifiers?.findIndex(({ kind }) => kind === ts.SyntaxKind.DeclareKeyword) ?? -1;
    // The native parser checks the direct declare statement path. Export and
    // decorator paths can retain a redundant declare modifier.
    if (enclosingAmbient && parent !== sourceFile && declareIndex === 0 && ts.isStatement(node)) {
      return reject(redundantDeclareError);
    }
    // Oxc's decorated-class path enters the declaration's ambient context only
    // when the decorators come before `export`. Preserve its admission boundary.
    const firstModifier = node.modifiers?.find(({ kind }) =>
      kind === ts.SyntaxKind.Decorator || kind === ts.SyntaxKind.ExportKeyword);
    const decoratedClass = ts.isClassDeclaration(node) && node.modifiers?.some(ts.isDecorator);
    const entersAmbient = declareIndex >= 0 && (!decoratedClass || firstModifier.kind === ts.SyntaxKind.Decorator &&
      node.modifiers.some(({ kind }) => kind === ts.SyntaxKind.ExportKeyword));
    const ambient = enclosingAmbient || entersAmbient;
    // Oxc enters +Await in static blocks, even in a .cts source.
    const awaitAllowed = ts.isFunctionLike(node) ? !!node.modifiers?.some(({ kind }) => kind === ts.SyntaxKind.AsyncKeyword)
      : ts.isModuleDeclaration(node) ? false : ts.isClassStaticBlockDeclaration(node) ? true : enclosingAwait;
    const grammarError = typeScriptParameterGrammar(ts, node, parent, ambient) ?? typeScriptVariance(ts, node) ??
      typeScriptDeclarationGrammar(ts, sourceFile, node, parent, ambient, declareIndex) ??
      typeScriptVariableGrammar(ts, sourceFile, node, ambient, awaitAllowed);
    if (grammarError) return reject(grammarError);
    if (ts.isIndexSignatureDeclaration(node) && invalidIndexParameterType(ts, node.parameters[0]?.type)) {
      return reject("Unsupported literal or keyword index parameter type");
    }
    const isInterface = ts.isInterfaceDeclaration(node);
    if (isInterface || ts.isTypeLiteralNode(node)) {
      for (const [index, member] of node.members.entries()) {
        const error = typeMemberGrammar(ts, member);
        if (error) return reject(error);
        if (!isInterface) continue;
        const record = typeScriptInterfaceMemberRecord(ts, sourceFile, node, member, index);
        if (record) records.push(record);
        else unsupported = true;
      }
    }
    // Decorator expressions are parsed before this declaration enters its
    // own ambient scope. A surrounding ambient scope still applies.
    ts.forEachChild(node, (child) => {
      const decorator = ts.isDecorator(child);
      pending.push([child, decorator ? enclosingAmbient : ambient, decorator ? enclosingAwait : awaitAllowed, node]);
    });
  }
  if (unsupported) return reject("Unsupported interface accessor or member key", "unsupported_member");
  return { status: "accepted", diagnostics: [], interfaceMembers: materializeInterfaceMemberRecords(source, records) };
}

/** Oxc-only rehearsal for the future native candidate, with the same finite wire shape. */
export function projectOxcInterfaceMembers(oxc, filename, raw) {
  assert.ok(Buffer.isBuffer(raw), "Pass original UTF-8 bytes");
  if (!extensions.has(extname(filename))) return reject("Interface member projection requires TypeScript");
  if (!isUtf8(raw)) return reject("Source is not valid UTF-8");
  const source = raw.toString("utf8");
  const parsed = oxc.parseSync(filename, source, { astType: "ts" });
  if (parsed.errors.length) return refused(parsed.errors);
  const kinds = new Map([
    ["TSPropertySignature", "property"], ["TSMethodSignature", "method"],
    ["TSCallSignatureDeclaration", "call"], ["TSConstructSignatureDeclaration", "construct"],
    ["TSIndexSignature", "index"],
  ]);
  const range = (node) => node ? [node.start, node.end] : null;
  const pending = [[parsed.program, nativeDeclarationFile(filename), extname(filename) !== ".cts"]];
  const records = [];
  let unsupported = false;
  while (pending.length) {
    const [node, enclosingAmbient, enclosingAwait, parent] = pending.pop();
    const leadingDecorator = node.type === "ClassDeclaration" ? node.decorators?.[0] : undefined;
    const decoratorsBeforeExport = parent?.type === "ExportNamedDeclaration" &&
      leadingDecorator?.start < parent.start;
    if (enclosingAmbient && node.declare && !leadingDecorator && ambientDeclarationKinds.has(node.type) &&
        parent?.type !== "Program" && parent?.type !== "ExportNamedDeclaration" &&
        parent?.type !== "ExportDefaultDeclaration") {
      return refused([{ code: "native_0159_projection_grammar", message: redundantDeclareError }]);
    }
    const entersAmbient = node.declare === true && (!leadingDecorator || decoratorsBeforeExport);
    const ambient = enclosingAmbient || entersAmbient;
    const awaitAllowed = ["FunctionDeclaration", "FunctionExpression", "ArrowFunctionExpression"].includes(node.type) ? node.async
      : node.type === "TSModuleDeclaration" ? false : node.type === "StaticBlock" ? true : enclosingAwait;
    const error = oxcNativeGrammar(node, parent, source, parsed.comments, ambient, awaitAllowed);
    if (error) return refused([{ code: "native_0159_projection_grammar", message: error }]);
    if (node.type === "TSInterfaceDeclaration") {
      for (const [index, member] of node.body.body.entries()) {
        const kind = kinds.get(member.type);
        if (!kind || (member.type === "TSMethodSignature" && member.kind !== "method")) {
          unsupported = true;
          continue;
        }
        const key = member.key;
        const keyKind = !key ? null : member.computed ? "computed" : key.type === "Identifier" ? "identifier"
          : key.type === "Literal" && typeof key.value === "string" ? "string"
            : key.type === "Literal" && typeof key.value === "number" ? "number" : null;
        if (key && !keyKind) {
          unsupported = true;
          continue;
        }
        records.push({
          kind, owner: node.id.start, index, span: range(member),
          key: key ? { kind: keyKind, span: range(key) } : null,
          optional: !!member.optional, readonly: !!member.readonly,
          typeSpan: range((member.typeAnnotation ?? member.returnType)?.typeAnnotation),
        });
      }
    }
    for (const key of oxc.visitorKeys[node.type] ?? []) {
      const value = node[key];
      if (Array.isArray(value)) {
        for (const child of value) if (child) {
          const decorator = child.type === "Decorator";
          pending.push([child, decorator ? enclosingAmbient : ambient, decorator ? enclosingAwait : awaitAllowed, node]);
        }
      } else if (value) {
        const decorator = value.type === "Decorator";
        pending.push([value, decorator ? enclosingAmbient : ambient, decorator ? enclosingAwait : awaitAllowed, node]);
      }
    }
  }
  if (unsupported) return reject("Unsupported interface accessor or member key", "unsupported_member");
  return { status: "accepted", diagnostics: [], interfaceMembers: materializeInterfaceMemberRecords(source, records) };
}

/** Send unchanged original bytes to the native CLI; a refusal must have no stdout. */
export function projectNativeInterfaceMembers(probe, filename, raw, execute = spawnSync) {
  const result = execute(probe, ["--interface-members", "--stdin", filename], {
    input: raw, encoding: "utf8", timeout: nativeTimeoutMs, maxBuffer: nativeMaxBuffer,
  });
  if (result.error) throw result.error;
  if (result.status === 2) {
    assert.equal(result.stdout, "", "Native refusal emitted partial interface-member facts");
    assert.ok(result.stderr.trim(), "Native refusal has no diagnostic");
    return reject(result.stderr.trim());
  }
  assert.equal(result.status, 0, result.stderr || `Native candidate terminated: ${result.signal}`);
  assert.equal(result.stderr, "", "Native success emitted unexpected diagnostics");
  return JSON.parse(result.stdout);
}

/** Compare each original file, preserving empty files, duplicate occurrences and order. */
export function compareInterfaceMemberSources(ts, sources, pin, candidate) {
  assert.ok(sources.length, "No TypeScript originals supplied");
  const paths = sources.map(({ source }) => source);
  assert.equal(new Set(paths).size, paths.length, "Duplicate source path");
  assert.deepEqual(paths, [...paths].sort(), "Source inventory must be sorted");
  const digest = createHash("sha256");
  const summary = {
    files: sources.length, exactFiles: 0, filesWithMembers: 0, members: 0, disagreements: 0,
    byKind: Object.fromEntries(memberKinds.map((kind) => [kind, 0])),
  };
  const files = sources.map(({ source, raw }) => {
    const sha256 = createHash("sha256").update(raw).digest("hex");
    digest.update(`${JSON.stringify(source)}\t${sha256}\n`);
    const reference = projectTypeScriptInterfaceMembers(ts, source, raw);
    const observed = candidate(source, raw);
    const file = { source, bytes: raw.length, sha256 };
    // Count the reference denominator even when a candidate omits or changes it.
    if (reference.interfaceMembers.length) summary.filesWithMembers++;
    for (const { kind } of reference.interfaceMembers) {
      summary.members++;
      summary.byKind[kind]++;
    }
    if (reference.status !== "accepted" || !isDeepStrictEqual(reference, observed)) {
      summary.disagreements++;
      file.disagreement = { reference, candidate: observed };
      return file;
    }
    summary.exactFiles++;
    file.interfaceMembers = reference.interfaceMembers;
    return file;
  });
  const sourceManifestSha256 = digest.digest("hex");
  assert.equal(sourceManifestSha256, pin, "Source inventory differs from its registered digest");
  return { schema: 1, projection: "typescript-interface-members", sourceManifestSha256,
    oracle: { name: "typescript", version: ts.version }, summary, files };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [typescript, oxcDirectory, root, pin, output, flag, nativeProbe, ...extra] = process.argv.slice(2);
  assert.ok(typescript && oxcDirectory && root && /^[a-f0-9]{64}$/u.test(pin) && output && !extra.length &&
    ((!flag && !nativeProbe) || (flag === "--native-probe" && nativeProbe)),
  "Usage: node compare_typescript_interface_members.mjs TYPESCRIPT_DIR OXC_DIR SOURCE_ROOT SOURCE_SHA256 OUTPUT_JSON [--native-probe JAVASCRIPT_PROBE]");
  const oxc = nativeProbe ? null : await loadOxc(oxcDirectory);
  const sources = sourceFiles(root).map((source) => ({ source, raw: readFileSync(join(root, source)) }));
  const report = compareInterfaceMemberSources(loadTypeScript(typescript), sources, pin,
    (source, raw) => nativeProbe ? projectNativeInterfaceMembers(resolve(nativeProbe), source, raw)
      : projectOxcInterfaceMembers(oxc, source, raw));
  report.candidate = nativeProbe ? {
    name: "javascript-probe", oxcVersion: "0.159.0", mode: "native",
    sha256: createHash("sha256").update(readFileSync(nativeProbe)).digest("hex"),
  } : { name: "oxc-parser", version: "0.95.0", astType: "ts", mode: "rehearsal" };
  writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n");
  console.log(JSON.stringify(report.summary, null, 2));
  if (!report.summary.members || report.summary.disagreements) process.exitCode = 1;
}
