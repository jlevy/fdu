// Compare an inventory-only resolver with Node on pinned JavaScript sources.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { linkSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, extname, isAbsolute, join, posix, relative, resolve, sep } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { isDeepStrictEqual } from "node:util";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { loadTypeScript, projectImports } from "./collect_typescript_declaration_oracle.mjs";
import { sourceInventory } from "./compare_typescript_relative_targets.mjs";

const extensions = new Set([".js", ".mjs", ".cjs", ".jsx"]);
const nodeVersion = "v24.18.0";
const currentSegment = /^(?:\.|%2e)$/iu;
const parentSegment = /^(?:\.|%2e){2}$/iu;

export function assertPinnedNode() {
  assert.equal(process.version, nodeVersion, "Use the pinned Node version");
  const parent = new URL("file:///fdu-node-parent-check/source.mjs");
  assert.equal(import.meta.resolve("./probe.mjs", parent), new URL("./probe.mjs", parent).href,
    "Pass --experimental-import-meta-resolve to enable the explicit parent URL");
}

function excluded(reason, path) {
  return { status: "excluded", reason, ...(path === undefined ? {} : { path }) };
}

function specifierExclusion(specifier) {
  if (!/^\.{1,2}(?:[/\\]|$)/u.test(specifier)) {
    if (specifier.startsWith("#")) return "package_import";
    if (/^(?:\/|[a-z][a-z\d+.-]*:)/iu.test(specifier)) return "absolute_or_url";
    return "bare_specifier";
  }
  const hash = specifier.indexOf("#");
  const query = specifier.indexOf("?");
  if (query !== -1 && (hash === -1 || query < hash)) return hash === -1 ? "url_query" : "url_query_and_fragment";
  if (hash !== -1) return "url_fragment";
  if (/[\\\u0000-\u001f\u007f]/u.test(specifier) || specifier.endsWith(" ")) return "nonportable_spelling";
  return null;
}

function fileOutcome(path) {
  const extension = extname(path);
  if (extension === ".cjs") return excluded("commonjs_target", path);
  if (extension === ".jsx") return excluded("jsx_target", path);
  assert.ok(extension === ".js" || extension === ".mjs", `Unexpected source target: ${path}`);
  return { status: "resolved", path };
}

/** Apply relative URL path rules without consulting the host filesystem or Node's resolver. */
export function resolveEsmInventoryTarget(inventory, source, specifier) {
  const exclusion = specifierExclusion(specifier);
  if (exclusion) return excluded(exclusion);

  const segments = source.split("/").slice(0, -1).map((segment) => encodeURIComponent(segment));
  // URL input replaces lone surrogates before any percent escapes are decoded.
  const specifierSegments = specifier.toWellFormed().split("/");
  for (const segment of specifierSegments) {
    if (currentSegment.test(segment)) continue;
    if (parentSegment.test(segment)) {
      if (!segments.length) return excluded("outside_inventory");
      segments.pop();
    } else segments.push(segment);
  }
  let decoded;
  try {
    decoded = segments.map((segment) => decodeURIComponent(segment));
  } catch (error) {
    if (error instanceof URIError) return { status: "invalid_file_path" };
    throw error;
  }
  if (decoded.some((segment) => /[/\\\0]/u.test(segment))) return { status: "invalid_file_path" };
  const path = decoded.filter(Boolean).join("/") || ".";
  const last = specifierSegments.at(-1);
  const directoryOnly = last === "" || currentSegment.test(last) || parentSegment.test(last);
  if (!directoryOnly && inventory.files.has(path)) return fileOutcome(path);
  if (inventory.directories.has(path)) return { status: "directory", path };
  return { status: "missing", path };
}

function outsideRoot(path) {
  return isAbsolute(path) || path === ".." || path.startsWith(`..${sep}`);
}

function exactEntry(root, path) {
  if (!path) return "directory";
  const segments = path.split(sep);
  let parent = root;
  for (const [index, name] of segments.entries()) {
    const entry = readdirSync(parent, { withFileTypes: true }).find((entry) => entry.name === name);
    if (entry?.isDirectory()) parent = join(parent, name);
    else return entry?.isFile() && index === segments.length - 1 ? "file" : "missing";
  }
  return "directory";
}

/** Resolve from a real parent in the inventory mirror, without importing any project module. */
export function resolveNodeEsmTarget(root, source, specifier) {
  const exclusion = specifierExclusion(specifier);
  if (exclusion) return excluded(exclusion);
  const parent = pathToFileURL(join(root, source));
  const protocolRoot = pathToFileURL(`${root}${sep}`).href;
  // A path that leaves the snapshot cannot re-enter via the mirror's on-disk name.
  let prefix = new URL("./", parent);
  for (const segment of specifier.split("/")) {
    prefix = new URL(`./${segment}/`, prefix);
    if (!prefix.href.startsWith(protocolRoot)) return excluded("outside_inventory");
  }
  const requested = new URL(specifier, parent);
  if (!requested.href.startsWith(protocolRoot)) return excluded("outside_inventory");

  let resolved;
  try {
    resolved = import.meta.resolve(specifier, parent);
  } catch (error) {
    if (error instanceof URIError || error.code === "ERR_INVALID_MODULE_SPECIFIER" || error.code === "ERR_INVALID_FILE_URL_PATH") {
      return { status: "invalid_file_path" };
    }
    if (error.code !== "ERR_UNSUPPORTED_DIR_IMPORT" && error.code !== "ERR_MODULE_NOT_FOUND") throw error;
  }
  const requestedPath = fileURLToPath(requested);
  if (requestedPath.includes("\0")) return { status: "invalid_file_path" };
  const relativePath = relative(root, requestedPath);
  assert.ok(!outsideRoot(relativePath), `Node URL traversed outside the inventory: ${requested.href}`);
  const path = relativePath.split(sep).join("/") || ".";
  // Confirm exact entry names even on case-insensitive hosts. Resolution alone can return a missing URL.
  const entry = exactEntry(root, relativePath);
  if (entry === "directory") return { status: "directory", path };
  if (entry === "missing" || requestedPath.endsWith(sep)) return { status: "missing", path };
  assert.equal(relative(root, fileURLToPath(resolved)), relativePath, "Node selected a different file");
  return fileOutcome(path);
}

export function javascriptFilesBelow(root) {
  const files = [];
  const pending = [""];
  while (pending.length) {
    const parent = pending.pop();
    for (const entry of readdirSync(join(root, parent), { withFileTypes: true })) {
      const path = posix.join(parent, entry.name);
      if (entry.isDirectory()) pending.push(path);
      else if (entry.isFile() && extensions.has(extname(entry.name))) files.push(path);
    }
  }
  return files.sort();
}

export function withNodeInventory(inventory, run) {
  const scratch = mkdtempSync(join(tmpdir(), "fdu-node-esm-inventory-"));
  try {
    const root = join(realpathSync(scratch), "sources");
    const empty = join(scratch, "empty-source");
    mkdirSync(root);
    writeFileAtomicSync(empty, "");
    for (const path of inventory.files) {
      assert.ok(extensions.has(extname(path)), `Unsupported JavaScript inventory file: ${path}`);
      const file = join(root, path);
      mkdirSync(dirname(file), { recursive: true });
      linkSync(empty, file);
    }
    assert.deepEqual(javascriptFilesBelow(root), [...inventory.files].sort(), "Node mirror changed a source path");
    return run(root);
  } finally {
    rmSync(scratch, { recursive: true });
  }
}

function sourceRole(ts, source, raw) {
  const extension = extname(source);
  if (extension === ".cjs") return "commonjs_source";
  if (extension === ".jsx") return "jsx_source";
  const pending = [ts.createSourceFile(source, raw.toString("utf8"), ts.ScriptTarget.Latest, false, ts.ScriptKind.JSX)];
  while (pending.length) {
    const node = pending.pop();
    if (ts.isJsxElement(node) || ts.isJsxSelfClosingElement(node) || ts.isJsxFragment(node)) return "jsx_source";
    ts.forEachChild(node, (child) => { pending.push(child); });
  }
  return "esm_policy";
}

function tally(counts, key) {
  counts[key] = (counts[key] ?? 0) + 1;
}

function compareCorpus(ts, sourceRoot, pin, written, writtenSha256) {
  assert.equal(written.schema, 1);
  assert.equal(written.language, "javascript");
  assert.deepEqual(written.oracle, { name: "oxc-parser", version: "0.95.0", astType: "ts" });
  assert.equal(written.sourceManifestSha256, pin);
  const paths = javascriptFilesBelow(sourceRoot);
  const inventory = sourceInventory(paths);
  const references = new Map(written.cases.map((item) => [item.source, item]));
  assert.ok(paths.length && references.size === paths.length && references.size === written.cases.length,
    "Written oracle inventory must cover exactly the original files");
  const digest = createHash("sha256");
  const table = () => Object.create(null);
  const summary = {
    files: paths.length, bytes: 0, writtenAgreementFiles: 0, writtenMismatches: 0,
    written: 0, compared: 0, resolvedFiles: 0, disagreements: 0,
    writtenByKind: table(), comparedByKind: table(), outcomes: table(), exclusions: table(), sourceRoles: table(),
  };
  const files = [];
  withNodeInventory(inventory, (mirror) => {
    for (const source of paths) {
      const raw = readFileSync(join(sourceRoot, source));
      const sha256 = createHash("sha256").update(raw).digest("hex");
      digest.update(`${JSON.stringify(source)}\t${sha256}\n`);
      summary.bytes += raw.length;
      const oxc = references.get(source);
      assert.ok(oxc && oxc.sha256 === sha256 && oxc.bytes === raw.length, `Written oracle source differs: ${source}`);
      const typescript = projectImports(ts, source, raw);
      const file = { source, bytes: raw.length, sha256 };
      files.push(file);
      if (typescript.status !== "accepted" || !isDeepStrictEqual(typescript.imports, oxc.facts)) {
        summary.writtenMismatches++;
        file.writtenDisagreement = { typescript, oxc };
        continue;
      }
      summary.writtenAgreementFiles++;
      const role = sourceRole(ts, source, raw);
      file.role = role;
      tally(summary.sourceRoles, role);
      file.occurrences = [];
      let resolved = false;
      for (const fact of oxc.facts) {
        summary.written++;
        tally(summary.writtenByKind, fact.kind);
        const candidate = role === "esm_policy" ? resolveEsmInventoryTarget(inventory, source, fact.specifier) : excluded(role);
        const occurrence = { ...fact, candidate };
        file.occurrences.push(occurrence);
        if (role === "esm_policy") {
          const node = resolveNodeEsmTarget(mirror, source, fact.specifier);
          occurrence.reference = node;
          if (!isDeepStrictEqual(candidate, node)) summary.disagreements++;
        }
        if (candidate.status === "excluded") {
          tally(summary.exclusions, candidate.reason);
          continue;
        }
        summary.compared++;
        tally(summary.comparedByKind, fact.kind);
        tally(summary.outcomes, candidate.status);
        if (candidate.status === "resolved") resolved = true;
      }
      if (resolved) summary.resolvedFiles++;
    }
  });
  const sourceManifestSha256 = digest.digest("hex");
  assert.equal(sourceManifestSha256, pin, "Source inventory differs from its registered digest");
  return {
    schema: 1, sourceManifestSha256, writtenSha256,
    oracle: { name: "node", version: process.version, api: "import.meta.resolve", parent: "real path in empty source mirror" },
    policy: {
      source: "ESM lookup applied to .js and .mjs without JSX under the supplied inventory",
      specifiers: "relative written static imports, source re-exports, and literal dynamic imports",
      lookup: "exact case and file identity with directories implied by kept files. No extension or index fallback",
      boundary: "a path that leaves the source inventory is excluded even if later segments would re-enter it",
      urlSpelling: "lone surrogates become U+FFFD before percent escapes are decoded",
      exclusions: "CJS and JSX source or target formats, nonrelative requests, escapes, query and fragment identity, and nonportable spelling",
      projectInputs: "the file-only mirror contains no symlinks or package and config files, and supplies no aliases or loaders",
    },
    summary, files,
  };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [typescript, sourceRoot, sourceManifestSha256, writtenPath, output, ...extra] = process.argv.slice(2);
  assert.ok(typescript && sourceRoot && /^[a-f0-9]{64}$/u.test(sourceManifestSha256) && writtenPath && output && !extra.length,
    "Usage: node --experimental-import-meta-resolve compare_javascript_esm_relative_targets.mjs TYPESCRIPT_DIR SOURCE_ROOT SOURCE_SHA256 OXC_WRITTEN_JSON OUTPUT_JSON");
  assertPinnedNode();
  const written = readFileSync(writtenPath);
  const report = compareCorpus(loadTypeScript(typescript), sourceRoot, sourceManifestSha256,
    JSON.parse(written), createHash("sha256").update(written).digest("hex"));
  writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n");
  console.log(JSON.stringify(report.summary, null, 2));
  if (!report.summary.outcomes.resolved || report.summary.writtenMismatches || report.summary.disagreements) process.exitCode = 1;
}
