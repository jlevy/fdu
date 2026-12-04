// Independent whole-source declaration oracle; uses an existing installation only.
// node collect_typescript_declaration_oracle.mjs TYPESCRIPT_DIR SOURCE_FILE [SOURCE_FILE ...]
// Emits one JSON report per file; exits 1 if any input fails the syntactic gate.
// This freezes compare_js_ts_corpus.mjs's declaration denominator, not the wider
// proposed graph: top-level named functions and directly initialized generic arrows.
// The import and lexical entity projections are separate APIs. These projections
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

function parseSource(ts, filename, raw) {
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
