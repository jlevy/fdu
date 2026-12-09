// Independent whole-source declaration oracle; uses an existing installation only.
// node collect_typescript_declaration_oracle.mjs TYPESCRIPT_DIR SOURCE_FILE [SOURCE_FILE ...]
// Emits one JSON report per file; exits 1 if any input fails the syntactic gate.
// This freezes compare_js_ts_corpus.mjs's declaration denominator, not the wider
// proposed graph: top-level named functions and directly initialized generic arrows.
// The import, lexical entity, and class member projections are separate APIs. They
// describe written syntax and lexical ownership, without resolving symbols or modules.
import assert from "node:assert/strict";
import { isUtf8 } from "node:buffer";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { extname, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const require = createRequire(import.meta.url);
const extensions = new Set([".js", ".jsx", ".mjs", ".cjs", ".ts", ".tsx", ".mts", ".cts"]);

/** Load the explicitly supplied, pinned diagnostic frontend without installing it. */
export function loadTypeScript(packageDirectory) {
  assert.ok(packageDirectory, "Pass the installed TypeScript 5.9.3 package directory");
  const manifest = JSON.parse(readFileSync(resolve(packageDirectory, "package.json"), "utf8"));
  assert.equal(manifest.name, "typescript");
  assert.equal(manifest.version, "5.9.3");
  const ts = require(resolve(packageDirectory, manifest.main));
  assert.equal(ts.version, manifest.version);
  return ts;
}

/** Parse original bytes through the isolated compiler syntactic diagnostic gate. */
export function parseSource(ts, filename, raw) {
  assert.ok(extensions.has(extname(filename)), `Unsupported source extension: ${filename}`);
  assert.ok(Buffer.isBuffer(raw), "Pass the original UTF-8 bytes");
  if (!isUtf8(raw)) {
    return {
      diagnostics: [{ code: "invalid_utf8", start: null, end: null, message: "Source is not valid UTF-8" }],
    };
  }
  const source = raw.toString("utf8");
  const sourceFile = ts.createSourceFile(filename, source, ts.ScriptTarget.Latest, false);
  // An isolated in-memory program exposes the public syntactic diagnostic API.
  // parseDiagnostics alone misses forbidden TypeScript annotations in .js files.
  // No imports, package.json files, default libraries or tsconfig files are read.
  const host = {
    getSourceFile: (name) => name === filename ? sourceFile : undefined,
    getDefaultLibFileName: () => "",
    writeFile: () => { throw new Error("The declaration oracle must not emit files"); },
    getCurrentDirectory: () => "",
    getDirectories: () => [],
    fileExists: (name) => name === filename,
    readFile: (name) => name === filename ? source : undefined,
    getCanonicalFileName: (name) => name,
    useCaseSensitiveFileNames: () => true,
    getNewLine: () => "\n",
  };
  const program = ts.createProgram([filename], {
    noLib: true, noResolve: true, allowJs: true,
    target: ts.ScriptTarget.Latest, jsx: ts.JsxEmit.Preserve,
  }, host);
  const byte = (offset) => Buffer.byteLength(source.slice(0, offset));
  const diagnostics = program.getSyntacticDiagnostics(sourceFile).map((diagnostic) => ({
    code: diagnostic.code,
    start: diagnostic.start === undefined ? null : byte(diagnostic.start),
    end: diagnostic.start === undefined ? null : byte(diagnostic.start + (diagnostic.length ?? 0)),
    message: ts.flattenDiagnosticMessageText(diagnostic.messageText, "\n"),
  }));
  return { source, sourceFile, diagnostics };
}

/** Project only after the whole source passes TypeScript's syntactic diagnostics. */
export function projectDeclarations(ts, filename, raw) {
  const { source, sourceFile, diagnostics } = parseSource(ts, filename, raw);
  if (diagnostics.length) return { status: "native_rejected", diagnostics, declarations: [] };

  // Accepted identifier spans arrive in source order at code point boundaries.
  // Charge each source slice once instead of re-encoding every preceding prefix.
  let previousEnd = 0;
  let previousByteEnd = 0;
  const nameFact = (kind, name) => {
    const start = name.getStart(sourceFile);
    assert.ok(start >= previousEnd, "Declaration names must be visited in source order");
    const byteStart = previousByteEnd + Buffer.byteLength(source.slice(previousEnd, start));
    const byteEnd = byteStart + Buffer.byteLength(source.slice(start, name.end));
    previousEnd = name.end;
    previousByteEnd = byteEnd;
    return { kind, name: name.text, start: byteStart, end: byteEnd };
  };
  const declarations = [];
  let overload;
  // Export modifiers are part of the TS declaration node. Deliberately do not
  // recurse into bodies, namespaces, classes, function expressions or JSX children.
  for (const node of sourceFile.statements) {
    if (ts.isFunctionDeclaration(node) && node.name) {
      const fact = nameFact("function", node.name);
      const role = node.body ? "implementation" : "signature";
      const group = overload?.name === fact.name ? overload.group : fact.start;
      declarations.push({ ...fact, group, role });
      overload = role === "signature" ? { name: fact.name, group } : undefined;
      continue;
    }
    overload = undefined;
    if (ts.isVariableStatement(node)) {
      for (const { name, initializer } of node.declarationList.declarations) {
        if (ts.isIdentifier(name) && initializer && ts.isArrowFunction(initializer) && initializer.typeParameters) {
          declarations.push(nameFact("generic_arrow", name));
        }
      }
    }
  }
  return { status: "accepted", diagnostics: [], declarations };
}

/** Independently project written import occurrences with no module resolution. */
export function projectImports(ts, filename, raw) {
  const { source, sourceFile, diagnostics } = parseSource(ts, filename, raw);
  if (diagnostics.length) return { status: "native_rejected", diagnostics, imports: [] };

  const occurrences = [];
  const pending = [sourceFile];
  while (pending.length) {
    const node = pending.pop();
    let kind;
    let literal;
    let statementTypeOnly = false;
    if (ts.isImportDeclaration(node)) {
      kind = "static_import";
      literal = node.moduleSpecifier;
      statementTypeOnly = node.importClause?.isTypeOnly === true;
    } else if (ts.isExportDeclaration(node)) {
      kind = "export_from";
      literal = node.moduleSpecifier;
      statementTypeOnly = node.isTypeOnly === true;
    } else if (ts.isCallExpression(node) && node.expression.kind === ts.SyntaxKind.ImportKeyword) {
      kind = "dynamic_import";
      literal = node.arguments[0];
      while (literal && ts.isParenthesizedExpression(literal)) literal = literal.expression;
    }
    if (literal && ts.isStringLiteral(literal)) {
      occurrences.push({
        kind, start: literal.getStart(sourceFile), end: literal.end, specifier: literal.text, statementTypeOnly,
      });
    }
    ts.forEachChild(node, (child) => { pending.push(child); });
  }

  // Convert ordered UTF-16 source offsets in one traversal of the original text.
  occurrences.sort((left, right) => left.start - right.start || left.end - right.end);
  let previousEnd = 0;
  let previousByteEnd = 0;
  const imports = occurrences.map(({ kind, start, end, specifier, statementTypeOnly }) => {
    assert.ok(start >= previousEnd, "Import literal ranges must be disjoint");
    const raw = source.slice(start, end);
    const byteStart = previousByteEnd + Buffer.byteLength(source.slice(previousEnd, start));
    const byteEnd = byteStart + Buffer.byteLength(raw);
    previousEnd = end;
    previousByteEnd = byteEnd;
    return { kind, start: byteStart, end: byteEnd, raw, specifier, statementTypeOnly };
  });
  return { status: "accepted", diagnostics: [], imports };
}

function namedEntityKind(ts, node) {
  if (!node.name) return undefined;
  if (ts.isFunctionDeclaration(node)) return "function";
  if (ts.isClassDeclaration(node)) return "class";
  if (ts.isInterfaceDeclaration(node)) return "interface";
  if (ts.isTypeAliasDeclaration(node)) return "type_alias";
  if (ts.isEnumDeclaration(node)) return "enum";
  return undefined;
}

/** Project named lexical entities and the closest projected enclosing declaration. */
export function projectEntities(ts, filename, raw) {
  const { source, sourceFile, diagnostics } = parseSource(ts, filename, raw);
  if (diagnostics.length) return { status: "native_rejected", diagnostics, entities: [] };

  const occurrences = [];
  const pending = [{ node: sourceFile, owner: null }];
  while (pending.length) {
    const { node, owner } = pending.pop();
    const kind = namedEntityKind(ts, node);
    let enclosing = owner;
    if (kind) {
      const { name } = node;
      enclosing = { kind, name: name.text, start: name.getStart(sourceFile), end: name.end, owner };
      occurrences.push(enclosing);
    }
    ts.forEachChild(node, (child) => { pending.push({ node: child, owner: enclosing }); });
  }

  occurrences.sort((left, right) => left.start - right.start);
  let previousEnd = 0;
  let previousByteEnd = 0;
  for (const occurrence of occurrences) {
    const { start, end } = occurrence;
    assert.ok(start >= previousEnd, "Entity identifier ranges must be disjoint");
    occurrence.byteStart = previousByteEnd + Buffer.byteLength(source.slice(previousEnd, start));
    occurrence.byteEnd = occurrence.byteStart + Buffer.byteLength(source.slice(start, end));
    previousEnd = end;
    previousByteEnd = occurrence.byteEnd;
  }
  // A declaration in a decorator can precede its owner's identifier in source order.
  const entities = occurrences.map(({ kind, name, byteStart, byteEnd, owner }) => ({
    kind, name, start: byteStart, end: byteEnd, owner: owner?.byteStart ?? null,
  }));
  return { status: "accepted", diagnostics: [], entities };
}

export function memberOccurrence(ts, member, sourceFile, owner) {
  const isStatic = ts.getModifiers(member)?.some(({ kind }) => kind === ts.SyntaxKind.StaticKeyword) ?? false;
  let key = member.name;
  let kind;
  const computed = !!key && ts.isComputedPropertyName(key);
  if (ts.isConstructorDeclaration(member)) {
    // The compiler gives constructors no `name` node, including quoted names.
    // A static member named constructor is an ordinary method.
    key = member.getChildren(sourceFile).find((child) => (
      child.kind === ts.SyntaxKind.ConstructorKeyword || ts.isStringLiteral(child)
    ));
    assert.ok(key, "Constructor must have a source name token");
    kind = isStatic ? "method" : "constructor";
  } else {
    if (computed) key = key.expression;
    else if (!key || !(ts.isIdentifier(key) || ts.isPrivateIdentifier(key) || ts.isStringLiteral(key)
      || ts.isNumericLiteral(key) || ts.isBigIntLiteral(key))) return undefined;
    if (ts.isMethodDeclaration(member)) kind = "method";
    else if (ts.isGetAccessorDeclaration(member)) kind = "getter";
    else if (ts.isSetAccessorDeclaration(member)) kind = "setter";
    else if (ts.isPropertyDeclaration(member)) kind = "field";
    else return undefined;
  }
  return { kind, start: key.getStart(sourceFile), end: key.end, owner, static: isStatic, computed };
}

function utf8OffsetMap(source, offsets) {
  const byteOffsets = new Map();
  let previousOffset = 0;
  let previousByte = 0;
  for (const offset of [...offsets].sort((left, right) => left - right)) {
    previousByte += Buffer.byteLength(source.slice(previousOffset, offset));
    byteOffsets.set(offset, previousByte);
    previousOffset = offset;
  }
  return byteOffsets;
}

/** Project supported immediate members of named class declarations at any depth. */
export function projectMembers(ts, filename, raw) {
  const { status, diagnostics, members } = projectMemberKeys(ts, filename, raw);
  return { status, diagnostics, members };
}

/** Include the original expression inside a computed key's brackets, excluding edge trivia. */
export function projectMemberKeys(ts, filename, raw) {
  const { source, sourceFile, diagnostics } = parseSource(ts, filename, raw);
  if (diagnostics.length) return { status: "native_rejected", diagnostics, members: [], computedMembers: [] };

  const occurrences = [];
  const pending = [sourceFile];
  while (pending.length) {
    const node = pending.pop();
    if (ts.isClassDeclaration(node) && node.name) {
      const owner = node.name.getStart(sourceFile);
      for (const member of node.members) {
        const occurrence = memberOccurrence(ts, member, sourceFile, owner);
        if (occurrence) occurrences.push(occurrence);
      }
    }
    ts.forEachChild(node, (child) => { pending.push(child); });
  }

  occurrences.sort((left, right) => left.start - right.start);
  // A first member may follow an inner class in a heritage expression. Convert
  // every name and owner offset in source order before joining the records.
  const offsets = new Set();
  for (const { start, end, owner } of occurrences) {
    offsets.add(start);
    offsets.add(end);
    offsets.add(owner);
  }
  const byteOffsets = utf8OffsetMap(source, offsets);
  const members = [];
  const computedMembers = [];
  for (const { kind, start, end, owner, static: isStatic, computed } of occurrences) {
    const facts = computed ? computedMembers : members;
    facts.push({
      kind, name: source.slice(start, end), start: byteOffsets.get(start), end: byteOffsets.get(end),
      owner: byteOffsets.get(owner), static: isStatic,
    });
  }
  return { status: "accepted", diagnostics: [], members, computedMembers };
}

/** Project explicitly modified parameters of immediate constructors in named class declarations. */
export function projectParameterProperties(ts, filename, raw) {
  const { source, sourceFile, diagnostics } = parseSource(ts, filename, raw);
  if (diagnostics.length) return { status: "native_rejected", diagnostics, parameterProperties: [] };
  const rejected = (message, node) => ({
    status: "native_rejected", parameterProperties: [],
    diagnostics: [{
      code: "unsupported_parameter_property", message,
      start: node ? Buffer.byteLength(source.slice(0, node.getStart(sourceFile))) : null,
      end: node ? Buffer.byteLength(source.slice(0, node.end)) : null,
    }],
  });
  if (sourceFile.scriptKind !== ts.ScriptKind.TS && sourceFile.scriptKind !== ts.ScriptKind.TSX) {
    return rejected("Parameter property projection requires TypeScript");
  }

  const accessKinds = new Map([
    [ts.SyntaxKind.PublicKeyword, "public"], [ts.SyntaxKind.ProtectedKeyword, "protected"],
    [ts.SyntaxKind.PrivateKeyword, "private"],
  ]);
  const positions = new Set();
  const range = (node) => {
    if (!node) return null;
    const start = node.getStart(sourceFile);
    positions.add(start);
    positions.add(node.end);
    return [start, node.end];
  };
  const pending = [sourceFile];
  const occurrences = [];
  while (pending.length) {
    const node = pending.pop();
    if (ts.isClassDeclaration(node) || ts.isClassExpression(node)) {
      const owner = ts.isClassDeclaration(node) ? node.name?.getStart(sourceFile) : undefined;
      for (const declaration of node.members) {
        if (ts.isMethodDeclaration(declaration)) {
          // The pinned checker reports TS2369 for these written modifiers on a method parameter.
          const parameter = declaration.parameters.find((parameter) => ts.getModifiers(parameter)?.some(({ kind }) => (
            accessKinds.has(kind) || kind === ts.SyntaxKind.ReadonlyKeyword || kind === ts.SyntaxKind.OverrideKeyword
          )));
          if (parameter) return rejected("Parameter property requires a constructor implementation", parameter);
          continue;
        }
        if (!ts.isConstructorDeclaration(declaration)) continue;
        // TypeScript's syntactic diagnostics defer this grammar to the checker.
        // Use only written syntax here and leave binder and type diagnostics separate.
        const modifiers = ts.getModifiers(declaration) ?? [];
        if (modifiers.length > 1 || modifiers.some(({ kind }) => !accessKinds.has(kind))) {
          return rejected("Only one accessibility modifier is allowed on a constructor declaration", declaration);
        }
        if (ts.getDecorators(declaration)?.length || declaration.typeParameters?.length || declaration.type) {
          return rejected("A constructor declaration cannot have decorators, type parameters, or a return type", declaration);
        }
        if (declaration.body && (declaration.flags & ts.NodeFlags.Ambient)) {
          return rejected("An ambient constructor cannot have an implementation", declaration);
        }
        let seenOptional = false;
        for (const [index, parameter] of declaration.parameters.entries()) {
          if (ts.isIdentifier(parameter.name) && parameter.name.text === "this") {
            return rejected("A constructor cannot have a this parameter", parameter);
          }
          if (parameter.dotDotDotToken) {
            if (index !== declaration.parameters.length - 1 || parameter.questionToken || parameter.initializer) {
              return rejected("A rest parameter must be last and cannot have an optional marker or a default", parameter);
            }
          } else if (parameter.questionToken) {
            if (parameter.initializer) return rejected("An optional parameter cannot have an initializer", parameter);
            seenOptional = true;
          } else if (seenOptional && !parameter.initializer) {
            return rejected("A required parameter cannot follow an optional parameter", parameter);
          }
          if (!ts.isParameterPropertyDeclaration(parameter, declaration)) continue;
          if (!declaration.body) {
            return rejected("Parameter property requires a constructor implementation", parameter);
          }
          if (parameter.dotDotDotToken || !ts.isIdentifier(parameter.name) || parameter.name.text === "constructor") {
            return rejected("Parameter property requires a non-rest binding identifier", parameter);
          }
          const propertyModifiers = (ts.getModifiers(parameter) ?? []).map(({ kind }) => kind);
          const access = propertyModifiers.filter((kind) => accessKinds.has(kind));
          const readonly = propertyModifiers.includes(ts.SyntaxKind.ReadonlyKeyword);
          const override = propertyModifiers.includes(ts.SyntaxKind.OverrideKeyword);
          const ordered = [
            access[0], override ? ts.SyntaxKind.OverrideKeyword : undefined,
            readonly ? ts.SyntaxKind.ReadonlyKeyword : undefined,
          ].filter((kind) => kind !== undefined);
          if (propertyModifiers.length !== ordered.length || propertyModifiers.some((kind, index) => kind !== ordered[index])) {
            return rejected("Unsupported, repeated or out-of-order parameter property modifier", parameter);
          }
          if (owner === undefined) continue;
          const [start, end] = range(parameter.name);
          positions.add(owner);
          occurrences.push({
            kind: "parameter_property", name: source.slice(start, end), start, end, owner,
            accessibility: accessKinds.get(access[0]) ?? null, readonly, override,
            optional: !!parameter.questionToken, typeSpan: range(parameter.type),
            defaultSpan: range(parameter.initializer),
          });
        }
      }
    }
    ts.forEachChild(node, (child) => { pending.push(child); });
  }
  const offsets = utf8OffsetMap(source, positions);
  const byteSpan = (span) => span?.map((position) => offsets.get(position)) ?? null;
  occurrences.sort((left, right) => left.start - right.start);
  const parameterProperties = occurrences.map((occurrence) => ({
    ...occurrence, start: offsets.get(occurrence.start), end: offsets.get(occurrence.end),
    owner: offsets.get(occurrence.owner), typeSpan: byteSpan(occurrence.typeSpan),
    defaultSpan: byteSpan(occurrence.defaultSpan),
  }));
  return { status: "accepted", diagnostics: [], parameterProperties };
}

// Both ASTs supply UTF-16 positions independently. This only converts the coordinates
// and attaches the original spelling before the records are compared.
export function materializeHeritage(source, occurrences) {
  const positions = new Set();
  for (const { start, end, owner, reference, typeArguments } of occurrences) {
    positions.add(start);
    positions.add(end);
    positions.add(owner);
    for (const range of [reference, ...typeArguments]) {
      positions.add(range.start);
      positions.add(range.end);
    }
  }
  const offsets = utf8OffsetMap(source, positions);
  const spelling = ({ start, end }) => ({
    start: offsets.get(start), end: offsets.get(end), text: source.slice(start, end),
  });
  return occurrences.map(({ kind, start, end, owner, reference, typeArguments }) => ({
    kind, start: offsets.get(start), end: offsets.get(end), owner: offsets.get(owner),
    reference: { shape: reference.shape, ...spelling(reference) },
    typeArguments: typeArguments.map(spelling),
  })).sort((left, right) => left.start - right.start || left.end - right.end);
}

function heritageReferenceShape(ts, expression) {
  if (ts.isIdentifier(expression)) return "identifier";
  while (ts.isPropertyAccessExpression(expression) && !expression.questionDotToken && ts.isIdentifier(expression.name)) {
    expression = expression.expression;
    if (ts.isIdentifier(expression)) return "qualified_name";
  }
  return "expression";
}

// The parse diagnostics omit context checks made by getSuperContainer and
// getNewTargetContainer in TypeScript 5.9.3. Inspect the lexical syntax directly
// so diagnostic-suppression comments cannot admit an invalid reference.
function typescriptHeritageContext(ts, occurrence, usage) {
  let arrow = false;
  let parameterDecorator = false;
  for (let child = occurrence, frame = occurrence.parent; frame; child = frame, frame = frame.parent) {
    const { node } = frame;
    const entered = child.node;
    if (ts.isParameter(node) && ts.isDecorator(entered)) parameterDecorator = true;
    if (ts.isArrowFunction(node)) {
      arrow = true;
      continue;
    }
    if (usage === "new.target" && (ts.isEnumDeclaration(node) || ts.isModuleDeclaration(node))) return false;
    if (ts.isFunctionDeclaration(node) || ts.isFunctionExpression(node)) return usage === "new.target";
    const constructor = ts.isConstructorDeclaration(node);
    const method = constructor || ts.isMethodDeclaration(node) || ts.isGetAccessorDeclaration(node) || ts.isSetAccessorDeclaration(node);
    const initializer = ts.isClassStaticBlockDeclaration(node) || (ts.isPropertyDeclaration(node) && entered === node.initializer);
    if (method && entered !== node.body && !node.parameters.includes(entered)) continue;
    if (method && parameterDecorator && entered !== node.body) {
      parameterDecorator = false;
      continue;
    }
    if (!method && !initializer) continue;
    if (usage === "new.target") return constructor;
    const owner = frame.parent.node;
    if (ts.isObjectLiteralExpression(owner)) return usage === "super property";
    const derived = owner.heritageClauses?.some((clause) => clause.token === ts.SyntaxKind.ExtendsKeyword);
    if (!derived || (constructor && entered !== node.body)) return false;
    return usage === "super property" || (constructor && !arrow);
  }
  return false;
}

function typescriptHeritageUsage(ts, sourceFile, frame) {
  const { node, parent } = frame;
  if (ts.isMetaProperty(node) && node.keywordToken === ts.SyntaxKind.NewKeyword) {
    return node.name.getText(sourceFile) === "target" ? "new.target" : "invalid new meta-property";
  }
  if (node.kind !== ts.SyntaxKind.SuperKeyword) return null;
  const access = parent.node;
  if (access.expression === node && !access.questionDotToken) {
    if (ts.isPropertyAccessExpression(access) || ts.isElementAccessExpression(access)) return "super property";
    if (ts.isCallExpression(access)) return "super call";
  }
  return "bare super";
}

function validHeritagePrivateName(ts, occurrence, classPrivateNames) {
  const { node, parent } = occurrence;
  const use = parent.node;
  const access = ts.isPropertyAccessExpression(use) && use.name === node;
  const brandCheck = ts.isBinaryExpression(use) && use.left === node && use.operatorToken.kind === ts.SyntaxKind.InKeyword;
  if (!access && !brandCheck) return true;
  if (access && use.expression.kind === ts.SyntaxKind.SuperKeyword) return false;

  // A class's members can see its private names. The class's own heritage and
  // decorators inherit only the surrounding private-name environments.
  for (let child = occurrence, frame = parent; frame; child = frame, frame = frame.parent) {
    const names = classPrivateNames.get(frame.node);
    if (names?.has(node.text) && frame.node.members.includes(child.node)) return true;
  }
  return false;
}

/** Inspect written TypeScript heritage without resolving names or checking types. */
export function projectHeritage(ts, filename, raw) {
  const { source, sourceFile, diagnostics } = parseSource(ts, filename, raw);
  const refused = (diagnostics) => ({ status: "native_rejected", diagnostics, heritage: [], excluded: {} });
  if (diagnostics.length) return refused(diagnostics);
  const reject = (message) => refused([{ message }]);
  if (sourceFile.scriptKind !== ts.ScriptKind.TS && sourceFile.scriptKind !== ts.ScriptKind.TSX) {
    return reject("Heritage projection requires TypeScript");
  }
  const excluded = { classExpression: 0, anonymousClass: 0 };
  const range = (node) => ({ start: node.getStart(sourceFile), end: node.end });
  const pending = [{ node: sourceFile, insideHeritage: false }];
  const occurrences = [];
  const classPrivateNames = new WeakMap();
  while (pending.length) {
    const frame = pending.pop();
    const { node, insideHeritage } = frame;
    const usage = insideHeritage && typescriptHeritageUsage(ts, sourceFile, frame);
    if (usage && (usage === "bare super" || usage === "invalid new meta-property" || !typescriptHeritageContext(ts, frame, usage))) {
      return reject(`Invalid ${usage} context in heritage`);
    }
    if (insideHeritage && ts.isPrivateIdentifier(node) && !validHeritagePrivateName(ts, frame, classPrivateNames)) {
      return reject("Invalid private-name context in heritage");
    }
    if (insideHeritage && node.typeArguments && (!node.typeArguments.length || node.typeArguments.hasTrailingComma)) {
      return reject("Malformed heritage type argument list");
    }
    const isInterface = ts.isInterfaceDeclaration(node);
    const isClass = ts.isClassDeclaration(node) || ts.isClassExpression(node);
    if (isClass) {
      const names = node.members.filter((member) => member.name && ts.isPrivateIdentifier(member.name));
      if (names.length) classPrivateNames.set(node, new Set(names.map(({ name }) => name.text)));
    }
    if (isInterface || isClass) {
      const unprojected = ts.isClassExpression(node) ? "classExpression" : node.name ? null : "anonymousClass";
      let sawExtends = false;
      let sawImplements = false;
      for (const clause of node.heritageClauses ?? []) {
        const isExtends = clause.token === ts.SyntaxKind.ExtendsKeyword;
        if (!clause.types.length || clause.types.hasTrailingComma) return reject("Malformed heritage clause list");
        if (isExtends) {
          if (sawExtends || sawImplements || (!isInterface && clause.types.length !== 1)) {
            return reject("Invalid extends clause order or arity");
          }
          sawExtends = true;
        } else {
          if (isInterface || sawImplements) return reject("Invalid implements clause");
          sawImplements = true;
        }
        const kind = isInterface ? "interface_extends" : isExtends ? "class_extends" : "class_implements";
        for (const target of clause.types) {
          const shape = heritageReferenceShape(ts, target.expression);
          if (shape === "expression" && kind !== "class_extends") return reject("Type heritage requires a written name");
          if (unprojected) {
            excluded[unprojected]++;
            continue;
          }
          occurrences.push({
            kind, ...range(target), owner: node.name.getStart(sourceFile),
            reference: { shape, ...range(target.expression) }, typeArguments: (target.typeArguments ?? []).map(range),
          });
        }
      }
    }
    const childIsInHeritage = insideHeritage || ts.isHeritageClause(node);
    ts.forEachChild(node, (child) => { pending.push({ node: child, parent: frame, insideHeritage: childIsInHeritage }); });
  }
  return { status: "accepted", diagnostics: [], heritage: materializeHeritage(source, occurrences), excluded };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [packageDirectory, ...files] = process.argv.slice(2);
  assert.ok(files.length, "Usage: node collect_typescript_declaration_oracle.mjs TYPESCRIPT_DIR SOURCE_FILE [SOURCE_FILE ...]");
  const ts = loadTypeScript(packageDirectory);
  for (const filename of files) {
    const raw = readFileSync(filename);
    const result = projectDeclarations(ts, filename, raw);
    console.log(JSON.stringify({
      schema: 1,
      oracle: { name: "typescript", version: ts.version, diagnostics: "syntactic" },
      projection: "js-ts-top-level-declarations-v1",
      source: filename, bytes: raw.length,
      sha256: createHash("sha256").update(raw).digest("hex"),
      ...result,
    }));
    if (result.status !== "accepted") process.exitCode = 1;
  }
}
