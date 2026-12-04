// Compiler declaration evidence for the independently qualified alias RHS inventory.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { basename, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { byteOffsets } from "./compare_javascript_commonjs_requires.mjs";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";
import { projectTypeScriptAliasReferences, sourceFiles } from "./compare_typescript_alias_references.mjs";

const outcomes = () => ({ in_file_declaration: 0, alias_type_parameter: 0, source_import_binding: 0, unavailable: 0 });
const unavailable = (reason) => ({ outcome: "unavailable", reason });

function isolatedProgram(ts, filename, source) {
  // Preserve the declaration-file and dialect suffixes. Every file gets its own
  // Program, so script globals from another corpus file cannot enter its lookup.
  const virtualFilename = `/__fdu_alias_oracle__/${basename(filename)}`;
  const tree = ts.createSourceFile(virtualFilename, source, ts.ScriptTarget.Latest, true);
  const host = {
    getSourceFile: (name) => name === virtualFilename ? tree : undefined,
    getDefaultLibFileName: () => "",
    writeFile: () => { throw new Error("The alias binding oracle must not emit files"); },
    getCurrentDirectory: () => "/__fdu_alias_oracle__",
    getDirectories: () => [],
    directoryExists: () => false,
    fileExists: (name) => name === virtualFilename,
    readFile: (name) => name === virtualFilename ? source : undefined,
    getCanonicalFileName: (name) => name,
    useCaseSensitiveFileNames: () => true,
    getNewLine: () => "\n",
  };
  const program = ts.createProgram([virtualFilename], {
    noLib: true, noResolve: true, noEmit: true, types: [],
    target: ts.ScriptTarget.Latest, jsx: ts.JsxEmit.Preserve,
  }, host);
  assert.deepEqual(program.getSourceFiles(), [tree], "An isolated lookup must load exactly its original file");
  return { tree, checker: program.getTypeChecker() };
}

function nameParts(ts, name) {
  const parts = [];
  while (ts.isQualifiedName(name)) {
    parts.push(name.right);
    name = name.left;
  }
  return [...parts, name].reverse();
}

/** Record compiler symbols without chasing import aliases or evaluating sources. */
export function projectAliasBindings(ts, filename, raw) {
  const written = projectTypeScriptAliasReferences(ts, filename, raw);
  if (written.status !== "accepted") return written;
  if (!written.references.length) return { ...written, status: "observed" };

  const source = raw.toString("utf8");
  const { tree, checker } = isolatedProgram(ts, filename, source);
  const references = [];
  const pending = [tree];
  while (pending.length) {
    const node = pending.pop();
    if (ts.isTypeReferenceNode(node)) references.push(node);
    ts.forEachChild(node, (child) => { pending.push(child); });
  }
  const starts = byteOffsets(source, references.map((node) => node.getStart(tree)));
  const byStart = new Map(references.map((node) => [starts.get(node.getStart(tree)), node]));
  const positions = new Set();
  const span = (node) => {
    const start = node.getStart(tree);
    const end = node.end;
    assert.ok(start >= 0 && end >= start && end <= source.length, "Expected an original source span");
    positions.add(start);
    positions.add(end);
    return { start, end };
  };
  const importOrigin = (declaration) => {
    if (ts.isImportEqualsDeclaration(declaration)) {
      const module = declaration.moduleReference;
      const external = ts.isExternalModuleReference(module);
      return {
        kind: "equals", typeOnly: declaration.isTypeOnly,
        module: { ...span(external ? module.expression : module), kind: external ? "external" : "entity_name" },
      };
    }
    let clause;
    let kind;
    let imported;
    if (ts.isImportClause(declaration)) {
      clause = declaration;
      kind = "default";
    } else if (ts.isNamespaceImport(declaration)) {
      clause = declaration.parent;
      kind = "namespace";
    } else if (ts.isImportSpecifier(declaration)) {
      clause = declaration.parent.parent;
      kind = "named";
      imported = span(declaration.propertyName ?? declaration.name);
    } else return null;
    assert.ok(ts.isImportClause(clause) && ts.isImportDeclaration(clause.parent));
    return {
      kind, module: { ...span(clause.parent.moduleSpecifier), kind: "external" },
      typeOnly: clause.isTypeOnly || declaration.isTypeOnly === true,
      ...(imported ? { imported } : {}),
    };
  };
  const bindingAt = (node) => {
    const symbol = checker.getSymbolAtLocation(node);
    const declarations = symbol?.getDeclarations();
    if (!declarations?.length) return unavailable("no_authored_symbol");
    const records = [];
    const kinds = new Set();
    for (const declaration of declarations) {
      const name = declaration.name;
      if (declaration.getSourceFile() !== tree || !name ||
          !(ts.isIdentifier(name) || ts.isStringLiteral(name) || ts.isNumericLiteral(name))) {
        return unavailable("declaration_not_named_in_original");
      }
      const origin = importOrigin(declaration);
      const aliasParameter = ts.isTypeParameterDeclaration(declaration) && ts.isTypeAliasDeclaration(declaration.parent);
      const outcome = origin ? "source_import_binding" : aliasParameter ? "alias_type_parameter" : "in_file_declaration";
      kinds.add(outcome);
      records.push({
        kind: ts.SyntaxKind[declaration.kind], ...span(declaration), name: span(name),
        ...(origin ? { import: origin } : {}),
        ...(aliasParameter ? { aliasOwner: span(declaration.parent.name).start } : {}),
      });
    }
    const containsImport = kinds.has("source_import_binding");
    if (kinds.size !== 1) return { ...unavailable("mixed_source_bindings"), containsImport };
    records.sort((left, right) => left.start - right.start || left.end - right.end);
    return { outcome: [...kinds][0], declarations: records, containsImport };
  };
  const observations = written.references.map((reference) => {
    const node = byStart.get(reference.start);
    assert.ok(node, `${filename}: no TypeReference at qualified original anchor ${reference.start}`);
    let crossedImport = false;
    const bindings = nameParts(ts, node.typeName).map((part) => {
      const { containsImport = false, ...binding } = crossedImport
        ? unavailable("qualified_import_target_out_of_scope") : bindingAt(part);
      // An unavailable mixed symbol can still cross a source import boundary.
      crossedImport ||= containsImport;
      return { ...span(part), ...binding };
    });
    return { reference, bindings };
  });

  const bytes = byteOffsets(source, [...positions]);
  const spelling = ({ start, end }) => ({ start: bytes.get(start), end: bytes.get(end), text: source.slice(start, end) });
  const declarationRecord = ({ name, import: origin, aliasOwner, ...record }) => ({
    ...record, start: bytes.get(record.start), end: bytes.get(record.end), name: spelling(name),
    ...(origin ? { import: {
      ...origin, module: { ...spelling(origin.module), kind: origin.module.kind },
      ...(origin.imported ? { imported: spelling(origin.imported) } : {}),
    } } : {}),
    ...(aliasOwner !== undefined ? { aliasOwner: bytes.get(aliasOwner) } : {}),
  });
  const bound = observations.map(({ reference, bindings }) => {
    const materialized = bindings.map(({ declarations, ...binding }) => ({
      ...binding, ...spelling(binding),
      ...(declarations ? { declarations: declarations.map(declarationRecord) } : {}),
    }));
    assert.deepEqual(materialized.map(({ start, end, text }) => ({ start, end, text })), reference.name.parts,
      `${filename}: compiler name parts differ from the qualified written inventory`);
    return { ...reference, bindings: materialized };
  });
  return { ...written, status: "observed", references: bound };
}

/** Require exactly the independently qualified files and authored reference records. */
export function collectAliasBindingCorpus(ts, root, pin, qualified) {
  assert.equal(qualified.schema, 1);
  assert.equal(qualified.sourceManifestSha256, pin);
  assert.equal(qualified.oracle.name, "typescript");
  assert.equal(qualified.oracle.version, ts.version);
  assert.equal(qualified.candidate.name, "oxc-parser");
  assert.equal(qualified.candidate.version, "0.95.0");
  assert.equal(qualified.summary.disagreements, 0);
  assert.equal(qualified.summary.exactFiles, qualified.summary.files);
  assert.ok(["positive_references", "zero_references"].includes(qualified.expectation));
  const paths = sourceFiles(root);
  assert.ok(paths.length, "No TypeScript originals in the supplied root");
  assert.deepEqual(paths, qualified.files.map(({ source }) => source), "Qualified source inventory differs");
  assert.equal(paths.length, qualified.summary.files);
  const inventory = createHash("sha256");
  const originals = paths.map((source, index) => {
    const raw = readFileSync(join(root, source));
    const sha256 = createHash("sha256").update(raw).digest("hex");
    inventory.update(`${JSON.stringify(source)}\t${sha256}\n`);
    assert.equal(sha256, qualified.files[index].sha256, `${source}: qualified bytes differ`);
    assert.equal(raw.length, qualified.files[index].bytes, `${source}: qualified byte count differs`);
    return { source, sha256, raw };
  });
  assert.equal(inventory.digest("hex"), pin, "Source inventory differs from its registered digest");

  const summary = {
    files: paths.length, observedFiles: 0, aliases: 0, references: 0,
    qualified: 0, segments: 0, bindings: outcomes(), segmentBindings: outcomes(), unavailableReasons: {},
  };
  const files = originals.map(({ source, sha256, raw }, index) => {
    const observed = projectAliasBindings(ts, source, raw);
    assert.equal(observed.status, "observed", `${source}: compiler refused qualified source`);
    const { aliases, references, excluded } = observed;
    const written = references.map(({ bindings: _bindings, ...reference }) => reference);
    const expected = qualified.files[index];
    assert.deepEqual({ aliases, references: written, excluded },
      { aliases: expected.aliases, references: expected.references, excluded: expected.excluded },
      `${source}: bindings differ from the independently qualified written inventory`);
    summary.observedFiles++;
    summary.aliases += aliases;
    summary.references += references.length;
    for (const reference of references) {
      if (reference.bindings.length > 1) summary.qualified++;
      const terminal = reference.bindings.at(-1);
      summary.bindings[terminal.outcome]++;
      if (terminal.outcome === "unavailable") summary.unavailableReasons[terminal.reason] = (summary.unavailableReasons[terminal.reason] ?? 0) + 1;
      for (const binding of reference.bindings) {
        summary.segments++;
        summary.segmentBindings[binding.outcome]++;
      }
    }
    return { source, bytes: raw.length, sha256, ...observed };
  });
  assert.equal(summary.aliases, qualified.summary.aliases);
  assert.equal(summary.references, qualified.summary.references);
  assert.equal(summary.qualified, qualified.summary.qualified);
  assert.equal(summary.references === 0, qualified.expectation === "zero_references", "Written reference denominator differs");
  return {
    schema: 1, projection: "typescript-alias-compiler-bindings", sourceManifestSha256: pin,
    oracle: { typescript: ts.version, node: process.version }, expectation: qualified.expectation,
    scope: {
      inventory: "Every authored alias RHS reference in the supplied TypeScript/Oxc qualification receipt",
      lookup: "Public TypeChecker symbols in one original file with noLib, noResolve and no source execution",
      identity: "All named original declaration sites for each qualified-name segment, in UTF-8 byte offsets",
      imports: "Source import bindings are retained; qualified members beyond an import remain unavailable",
      limits: "Compiler symbol observations, not semantic validity, project resolution, imported target identity or runtime values",
    },
    summary, files,
  };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [typescript, root, pin, qualification, output, ...extra] = process.argv.slice(2);
  assert.ok(typescript && root && /^[a-f0-9]{64}$/u.test(pin) && qualification && output && !extra.length,
    "Usage: node collect_typescript_alias_binding_oracle.mjs TYPESCRIPT_DIR SOURCE_ROOT SHA256 QUALIFIED_JSON OUTPUT_JSON");
  assert.equal(process.version, "v24.18.0", "Use the pinned compiler oracle runtime");
  const qualificationBytes = readFileSync(qualification);
  const report = collectAliasBindingCorpus(loadTypeScript(typescript), root, pin, JSON.parse(qualificationBytes));
  report.qualificationSha256 = createHash("sha256").update(qualificationBytes).digest("hex");
  writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n");
  console.log(JSON.stringify(report.summary, null, 2));
}
