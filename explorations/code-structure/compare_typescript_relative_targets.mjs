// Replay written imports from a pinned TypeScript archive against an inventory-only resolver.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync, readdirSync } from "node:fs";
import { extname, join, posix, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { isDeepStrictEqual } from "node:util";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { loadTypeScript, projectImports } from "./collect_typescript_declaration_oracle.mjs";

const root = "/source-inventory";
const sourceExtensions = new Set([".ts", ".tsx", ".mts", ".cts"]);
const ordinaryExtensions = [".ts", ".tsx", ".d.ts", ".js", ".jsx"];
const jsxExtensions = [".tsx", ".ts", ".d.ts", ".jsx", ".js"];
const esmExtensions = [".mts", ".d.mts", ".mjs"];
const commonJsExtensions = [".cts", ".d.cts", ".cjs"];
const substitutions = new Map([
  [".ts", ordinaryExtensions], [".d.ts", ordinaryExtensions], [".js", ordinaryExtensions],
  [".tsx", jsxExtensions], [".jsx", jsxExtensions],
  ...esmExtensions.map((extension) => [extension, esmExtensions]),
  ...commonJsExtensions.map((extension) => [extension, commonJsExtensions]),
]);
const longestExtensions = [...substitutions.keys()].sort((left, right) => right.length - left.length);

function outsideInventory(path) {
  return path === ".." || path.startsWith("../");
}

export function sourceInventory(paths) {
  const files = new Set();
  const directories = new Set(["."]);
  for (const path of paths) {
    assert.ok(path === posix.normalize(path) && path !== "." && !path.endsWith("/")
      && !posix.isAbsolute(path) && !outsideInventory(path) && !/[\\\0]/u.test(path), path);
    assert.ok(substitutions.has(suffix(path)), `Inventory path is outside the supported source suffixes: ${path}`);
    assert.ok(!files.has(path), `Duplicate inventory file: ${path}`);
    files.add(path);
    for (let parent = posix.dirname(path); !directories.has(parent); parent = posix.dirname(parent)) {
      directories.add(parent);
    }
  }
  for (const path of files) assert.ok(!directories.has(path), `Inventory path is a file and directory: ${path}`);
  return { files, directories };
}

function classify(source, specifier) {
  if (!/^(?:\.{1,2})(?:[/\\]|$)/u.test(specifier)) return { excluded: "nonrelative" };
  if (/[\\?#\0]/u.test(specifier)) return { excluded: "nonstandard_spelling" };
  const path = posix.join(posix.dirname(source), specifier);
  if (outsideInventory(path.replace(/\/$/u, ""))) return { excluded: "outside_inventory" };
  return { path, directoryOnly: /(?:\/|(?:^|\/)\.{1,2})$/u.test(specifier) };
}

function suffix(path) {
  const name = posix.basename(path);
  const dot = name.lastIndexOf(".");
  return longestExtensions.find((extension) => name.endsWith(extension))
    ?? (dot === -1 ? "" : name.slice(dot));
}

/** Select a target by testing virtual files in the pinned Bundler search order. */
export function resolveInventoryTarget(inventory, source, specifier) {
  const { path, directoryOnly, excluded } = classify(source, specifier);
  if (excluded) return { excluded };

  const candidates = new Map();
  const add = (candidate, via) => {
    if (!candidates.has(candidate) && inventory.files.has(candidate)) candidates.set(candidate, via);
  };
  if (!directoryOnly) {
    const extension = suffix(path);
    if (extension) {
      const stem = path.slice(0, -extension.length);
      const replacements = substitutions.get(extension) ?? [`.d${extension}.ts`];
      for (const replacement of replacements) {
        add(stem + replacement, replacement === extension ? "written_extension" : "extension_substitution");
      }
    }
    for (const extension of ordinaryExtensions) add(path + extension, "implicit_extension");
  }
  for (const extension of ordinaryExtensions) add(posix.join(path, `index${extension}`), "directory_index");
  const [primary, ...shadowed] = candidates;
  return { target: primary?.[0] ?? null, via: primary?.[1] ?? "missing", shadowed: shadowed.map(([path]) => path) };
}

/** Ask TypeScript's path resolver about the same files without loading a project. */
export function resolveCompilerTarget(ts, inventory, source, specifier) {
  const { excluded } = classify(source, specifier);
  if (excluded) return { excluded };
  const relativePath = (path) => posix.relative(root, posix.resolve(root, path));
  const host = {
    fileExists: (path) => inventory.files.has(relativePath(path)),
    directoryExists: (path) => path === "/" || inventory.directories.has(relativePath(path) || "."),
    readFile: () => undefined,
    getCurrentDirectory: () => root,
    useCaseSensitiveFileNames: true,
  };
  const options = {
    module: ts.ModuleKind.ESNext, moduleResolution: ts.ModuleResolutionKind.Bundler,
    allowJs: true, allowImportingTsExtensions: true, noEmit: true, resolveJsonModule: false,
    resolvePackageJsonExports: false, resolvePackageJsonImports: false,
  };
  const result = ts.resolveModuleName(specifier, posix.join(root, source), options, host,
    undefined, undefined, ts.ModuleKind.ESNext).resolvedModule;
  if (!result) return { target: null };
  const target = relativePath(result.resolvedFileName);
  assert.ok(inventory.files.has(target), `Compiler returned a file outside the inventory: ${target}`);
  return { target };
}

function filesBelow(root) {
  const files = [];
  const pending = [""];
  while (pending.length) {
    const parent = pending.pop();
    for (const entry of readdirSync(join(root, parent), { withFileTypes: true })) {
      const path = posix.join(parent, entry.name);
      if (entry.isDirectory()) pending.push(path);
      else if (entry.isFile() && sourceExtensions.has(extname(entry.name))) files.push(path);
    }
  }
  return files.sort();
}

function compareCorpus(ts, sourceRoot, pins, written, writtenSha256) {
  assert.equal(written.schema, 1);
  assert.equal(written.language, "typescript");
  assert.deepEqual(written.oracle, { name: "oxc-parser", version: "0.95.0", astType: "ts" });
  assert.equal(written.sourceManifestSha256, pins);
  const paths = filesBelow(sourceRoot);
  assert.ok(paths.length, "No TypeScript originals in the supplied root");
  const inventory = sourceInventory(paths);
  const references = new Map(written.cases.map((item) => [item.source, item]));
  assert.ok(references.size === paths.length && references.size === written.cases.length,
    "Written oracle inventory must cover exactly the original files");
  const digest = createHash("sha256");
  const summary = {
    files: paths.length, bytes: 0, writtenAgreementFiles: 0, writtenMismatches: 0,
    written: 0, writtenTypeOnly: 0, compared: 0, resolved: 0, unresolved: 0, disagreements: 0,
    comparedTypeOnly: 0, resolvedTypeOnly: 0, resolvedFiles: 0,
    shadowedOccurrences: 0, exclusions: Object.create(null), writtenByKind: Object.create(null),
    comparedByKind: Object.create(null),
    byResolution: Object.create(null),
  };
  const files = [];
  for (const source of paths) {
    const bytes = readFileSync(join(sourceRoot, source));
    const sha256 = createHash("sha256").update(bytes).digest("hex");
    digest.update(`${JSON.stringify(source)}\t${sha256}\n`);
    summary.bytes += bytes.length;
    const oxc = references.get(source);
    assert.ok(oxc && oxc.sha256 === sha256 && oxc.bytes === bytes.length, `Written oracle source differs: ${source}`);
    const expected = projectImports(ts, source, bytes);
    const file = { source, bytes: bytes.length, sha256 };
    files.push(file);
    if (expected.status !== "accepted" || !isDeepStrictEqual(expected.imports, oxc.facts)) {
      summary.writtenMismatches++;
      file.writtenDisagreement = { typescript: expected, oxc };
      continue;
    }
    summary.writtenAgreementFiles++;
    file.occurrences = [];
    const resolvedBefore = summary.resolved;
    for (const fact of oxc.facts) {
      summary.written++;
      if (fact.statementTypeOnly) summary.writtenTypeOnly++;
      summary.writtenByKind[fact.kind] = (summary.writtenByKind[fact.kind] ?? 0) + 1;
      const candidate = resolveInventoryTarget(inventory, source, fact.specifier);
      if (candidate.excluded) {
        summary.exclusions[candidate.excluded] = (summary.exclusions[candidate.excluded] ?? 0) + 1;
        file.occurrences.push({ ...fact, candidate });
        continue;
      }
      const reference = resolveCompilerTarget(ts, inventory, source, fact.specifier);
      summary.compared++;
      summary.comparedByKind[fact.kind] = (summary.comparedByKind[fact.kind] ?? 0) + 1;
      if (fact.statementTypeOnly) summary.comparedTypeOnly++;
      summary.byResolution[candidate.via] = (summary.byResolution[candidate.via] ?? 0) + 1;
      if (candidate.target === null) summary.unresolved++;
      else {
        summary.resolved++;
        if (fact.statementTypeOnly) summary.resolvedTypeOnly++;
      }
      if (candidate.shadowed.length) summary.shadowedOccurrences++;
      if (reference.target !== candidate.target) summary.disagreements++;
      file.occurrences.push({ ...fact, candidate, reference });
    }
    if (summary.resolved > resolvedBefore) summary.resolvedFiles++;
  }
  const sourceManifestSha256 = digest.digest("hex");
  assert.equal(sourceManifestSha256, pins, "Source inventory differs from its registered digest");
  return {
    schema: 1, sourceManifestSha256, writtenSha256,
    oracle: { name: "typescript", version: ts.version, api: "resolveModuleName", mode: "Bundler" },
    policy: {
      inventory: "the pinned TypeScript files in this receipt",
      specifiers: "written static imports, source re-exports, and literal dynamic imports",
      lookup: "case-sensitive relative paths, source files and directory indexes only",
      projectInputs: "no package, config, alias, or symlink resolution",
      interpretation: "resolved source paths and explicit shadowing, without checking types or executing code",
    },
    summary, files,
  };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [typescript, sourceRoot, sourceManifestSha256, writtenPath, output, ...extra] = process.argv.slice(2);
  assert.ok(typescript && sourceRoot && /^[a-f0-9]{64}$/u.test(sourceManifestSha256) && writtenPath && output && !extra.length,
    "Usage: node compare_typescript_relative_targets.mjs TYPESCRIPT_DIR SOURCE_ROOT SOURCE_SHA256 OXC_WRITTEN_JSON OUTPUT_JSON");
  const written = readFileSync(writtenPath);
  const report = compareCorpus(loadTypeScript(typescript), sourceRoot, sourceManifestSha256,
    JSON.parse(written), createHash("sha256").update(written).digest("hex"));
  writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n");
  console.log(JSON.stringify(report.summary, null, 2));
  if (!report.summary.resolved || report.summary.writtenMismatches || report.summary.disagreements) process.exitCode = 1;
}
