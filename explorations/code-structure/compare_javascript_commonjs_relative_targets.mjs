// Compare a finite CommonJS path search with Node without executing project code.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { linkSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, rmSync } from "node:fs";
import { createRequire, isBuiltin } from "node:module";
import { tmpdir } from "node:os";
import { dirname, extname, isAbsolute, join, posix, relative, resolve, sep } from "node:path";
import { pathToFileURL } from "node:url";
import { isDeepStrictEqual } from "node:util";
import { writeFileAtomicSync } from "../../scripts/atomic-write.mjs";
import { projectBindings } from "./collect_javascript_commonjs_binding_oracle.mjs";
import { loadTypeScript } from "./collect_typescript_declaration_oracle.mjs";

const nodeVersion = "v24.18.0";
const defaultExtensions = [".js", ".json", ".node"];
const sourceExtensions = new Set([".js", ".cjs"]);
const reservedSegment = /^(?:con|prn|aux|nul|com[1-9¹²³]|lpt[1-9¹²³])(?:\.|$)/iu;

const excluded = (reason) => ({ status: "excluded", reason });
const missing = (path) => ({ status: "missing", path });
const resolved = (path, via) => ({ status: "resolved", path, via });
const fold = (path) => path.toLowerCase().normalize("NFC");
const dependencyPath = (segments) => segments.some((segment) => fold(segment) === "node_modules");
const packageFile = (path) => fold(posix.basename(path)) === "package.json";

function portableSegment(segment) {
  return segment.isWellFormed() && segment === segment.normalize("NFC") &&
    !/[\\\u0000-\u001f\u007f:<>?*"|]/u.test(segment) && !/[ .]$/u.test(segment) && !reservedSegment.test(segment);
}

export function assertPinnedCommonJsNode() {
  assert.equal(process.version, nodeVersion, "Use the pinned CommonJS resolver");
  assert.deepEqual(Object.keys(createRequire(import.meta.url).extensions), defaultExtensions,
    "CommonJS resolver must use the default extensions");
}

/** Index portable registered files and paths withheld for package-dependent lookup. */
export function commonJsInventory(paths) {
  const files = new Set();
  const packages = new Set();
  const directories = new Set(["."]);
  const registered = new Set();
  for (const path of paths) {
    const segments = path.split("/");
    assert.ok(segments.every((segment) => segment && portableSegment(segment) && segment !== "." && segment !== ".."),
      `Nonportable CommonJS inventory path: ${path}`);
    assert.ok(!registered.has(path), `Duplicate CommonJS inventory path: ${path}`);
    registered.add(path);
    if (dependencyPath(segments)) continue;
    if (packageFile(path)) packages.add(posix.dirname(path));
    else files.add(path);
    for (let parent = posix.dirname(path); !directories.has(parent); parent = posix.dirname(parent)) {
      directories.add(parent);
    }
  }
  const folded = new Map();
  for (const path of [...registered, ...directories]) {
    assert.ok(!folded.has(fold(path)), `Case-folded or file/directory inventory collision: ${path}`);
    folded.set(fold(path), path);
  }
  return { files, packages, directories, folded };
}

function inspectRequest(inventory, source, specifier) {
  assert.ok(inventory.files.has(source), `Source path is outside the inventory: ${source}`);
  if (specifier === "") return excluded("empty_request");
  if (isBuiltin(specifier)) return excluded("builtin");
  if (specifier.startsWith("#")) return excluded("package_import");
  if (/^(?:[/\\]|[a-z][a-z\d+.-]*:)/iu.test(specifier)) return excluded("absolute_or_url");
  if (!/^\.{1,2}(?:[/\\]|$)/u.test(specifier)) return excluded("bare_specifier");
  const parts = specifier.split("/");
  if (parts.some((part) => part && part !== "." && part !== ".." && !portableSegment(part))) {
    return excluded("nonportable_spelling");
  }
  const segments = source.split("/").slice(0, -1);
  for (const part of parts) {
    if (!part || part === ".") continue;
    if (part === "..") {
      if (!segments.length) return excluded("outside_inventory");
      segments.pop();
    } else segments.push(part);
  }
  if (dependencyPath(parts) || dependencyPath(segments)) return excluded("node_modules_path");
  const path = segments.join("/") || ".";
  const directoryOnly = ["", ".", ".."].includes(parts.at(-1));
  const filePaths = directoryOnly ? [] : [path, ...defaultExtensions.map((extension) => path + extension)];
  if (inventory.packages.has(path) || filePaths.some(packageFile)) return excluded("package_configuration");
  const possibleNames = [path, ...filePaths, ...defaultExtensions.map((extension) => posix.join(path, `index${extension}`))];
  if (possibleNames.some((name) => inventory.folded.has(fold(name)) && inventory.folded.get(fold(name)) !== name)) {
    return excluded("case_variant");
  }
  return { path, directoryOnly };
}

/** Look only at the immutable file inventory and the pinned extension order. */
export function resolveCommonJsInventoryTarget(inventory, source, specifier) {
  const lookup = inspectRequest(inventory, source, specifier);
  if (lookup.status) return lookup;
  const { path, directoryOnly } = lookup;
  if (!directoryOnly) {
    if (inventory.files.has(path)) return resolved(path, "exact");
    for (const extension of defaultExtensions) {
      if (inventory.files.has(path + extension)) return resolved(path + extension, "implicit_extension");
    }
  }
  if (inventory.directories.has(path)) {
    for (const extension of defaultExtensions) {
      const index = posix.join(path, `index${extension}`);
      if (inventory.files.has(index)) return resolved(index, "directory_index");
    }
  }
  return missing(path);
}

/** Ask Node to resolve the original string from a real parent in the inert mirror. */
export function resolveNodeCommonJsTarget(inventory, mirror, source, specifier) {
  const lookup = inspectRequest(inventory, source, specifier);
  if (lookup.status) return lookup;
  let result;
  try {
    result = createRequire(join(mirror, source)).resolve(specifier);
  } catch (error) {
    if (error.code === "MODULE_NOT_FOUND") return missing(lookup.path);
    throw error;
  }
  assert.ok(isAbsolute(result), `Node returned a nonpath result for ${specifier}`);
  const path = relative(mirror, result).split(sep).join("/");
  assert.ok(inventory.files.has(path), `Node selected a path outside the registered files: ${path}`);
  const via = path === lookup.path ? "exact" : posix.dirname(path) === lookup.path ? "directory_index" : "implicit_extension";
  return resolved(path, via);
}

function filePaths(root) {
  const files = [];
  const directories = [""];
  while (directories.length) {
    const parent = directories.pop();
    for (const entry of readdirSync(join(root, parent), { withFileTypes: true })) {
      const path = posix.join(parent, entry.name);
      if (entry.isDirectory()) directories.push(path);
      else {
        assert.ok(entry.isFile(), `Expected a regular CommonJS inventory file: ${path}`);
        files.push(path);
      }
    }
  }
  return files.sort();
}

export function withCommonJsMirror(inventory, run) {
  const scratch = mkdtempSync(join(realpathSync(tmpdir()), "fdu-node-commonjs-inventory-"));
  try {
    const mirror = join(scratch, "sources");
    const placeholder = join(scratch, "empty");
    mkdirSync(mirror);
    writeFileAtomicSync(placeholder, "");
    // An empty ancestor config shields Node from host package self-resolution.
    // It lives outside the searchable mirror, which contains empty files only.
    writeFileAtomicSync(join(scratch, "package.json"), "{}\n");
    for (const path of inventory.files) {
      const file = join(mirror, path);
      mkdirSync(dirname(file), { recursive: true });
      linkSync(placeholder, file);
    }
    assert.deepEqual(filePaths(mirror), [...inventory.files].sort(), "Node mirror changed a registered path");
    return run(mirror);
  } finally {
    rmSync(scratch, { recursive: true });
  }
}

function digestRecords(files) {
  const digest = createHash("sha256");
  for (const { path, sha256 } of files) digest.update(`${JSON.stringify(path)}\t${sha256}\n`);
  return digest.digest("hex");
}

function pinnedInputs(root, sourcePin, targetPin) {
  const targets = filePaths(root).map((path) => {
    const bytes = readFileSync(join(root, path));
    return { path, bytes: bytes.length, sha256: createHash("sha256").update(bytes).digest("hex") };
  });
  const sources = targets.filter(({ path }) => sourceExtensions.has(extname(path)));
  assert.ok(sources.length, "No CommonJS sources in the registered input");
  assert.equal(digestRecords(targets), targetPin, "CommonJS target inventory differs");
  assert.equal(digestRecords(sources), sourcePin, "CommonJS occurrence inventory differs");
  return { targets, sources };
}

function verifiedCalls(ts, root, sources, sourcePin, written, bindings) {
  assert.equal(written.projection, "javascript-commonjs-written-requires");
  assert.equal(bindings.projection, "javascript-commonjs-compiler-bindings");
  assert.match(written.candidateSha256, /^[a-f0-9]{64}$/u);
  for (const receipt of [written, bindings]) {
    assert.deepEqual(receipt.oracle, { typescript: "5.9.3", node: nodeVersion });
    assert.equal(receipt.sourceManifestSha256, sourcePin);
    assert.equal(receipt.summary.files, sources.length);
    assert.equal(receipt.files.length, sources.length);
  }
  assert.equal(written.summary.exactFiles, sources.length);
  assert.equal(bindings.summary.observedFiles, sources.length);
  const files = sources.map((source, index) => {
    const { status: writtenStatus, calls: occurrences, ...writtenFile } = written.files[index];
    const { status: bindingStatus, calls, ...bindingFile } = bindings.files[index];
    assert.deepEqual(writtenFile, source, "Written occurrence source differs");
    assert.deepEqual(bindingFile, source, "Binding occurrence source differs");
    assert.equal(writtenStatus, "exact", source.path);
    assert.equal(bindingStatus, "observed", source.path);
    assert.deepEqual(calls.map(({ binding, ...call }) => call), occurrences, `Written calls disagree: ${source.path}`);
    const raw = readFileSync(join(root, source.path));
    assert.equal(createHash("sha256").update(raw).digest("hex"), source.sha256, `Original source changed: ${source.path}`);
    assert.deepEqual(projectBindings(ts, source.path, raw), { status: "observed", calls },
      `CommonJS bindings disagree with the original source: ${source.path}`);
    return { ...source, calls };
  });
  const total = files.reduce((count, { calls }) => count + calls.length, 0);
  assert.ok(total, "No CommonJS occurrences to resolve");
  assert.equal(written.summary.calls, total);
  assert.equal(bindings.summary.calls, total);
  return files;
}

export function callLookupExclusion(call) {
  assert.ok(["wrapper_parameter", "local_binding", "compiler_unqualified"].includes(call.binding), "Unknown CommonJS binding status");
  if (call.binding !== "wrapper_parameter") return `binding_${call.binding}`;
  assert.ok(["quoted", "expression", "spread", "missing"].includes(call.request.kind), "Unknown CommonJS request kind");
  if (call.request.kind !== "quoted") return `request_${call.request.kind}`;
  if (call.optional) return "optional_call";
  if (call.arguments !== 1) return "argument_arity";
  assert.equal(typeof call.request.specifier, "string");
  return null;
}

const tally = (counts, key) => { counts[key] = (counts[key] ?? 0) + 1; };

function compareCorpus(ts, root, sourcePin, targetPin, written, bindings) {
  const { sources, targets } = pinnedInputs(root, sourcePin, targetPin);
  const files = verifiedCalls(ts, root, sources, sourcePin, written, bindings);
  const inventory = commonJsInventory(targets.map(({ path }) => path));
  const summary = {
    files: files.length, targetFiles: targets.length, stagedTargets: inventory.files.size,
    written: 0, compared: 0, resolved: 0, missing: 0, disagreements: 0,
    bindings: Object.create(null), exclusions: Object.create(null), via: Object.create(null),
  };
  withCommonJsMirror(inventory, (mirror) => {
    for (const file of files) {
      file.calls = file.calls.map((call) => {
        summary.written++;
        tally(summary.bindings, call.binding);
        const exclusion = callLookupExclusion(call);
        const candidate = exclusion ? excluded(exclusion) : resolveCommonJsInventoryTarget(inventory, file.path, call.request.specifier);
        if (candidate.status === "excluded") {
          tally(summary.exclusions, candidate.reason);
          return { ...call, candidate };
        }
        const reference = resolveNodeCommonJsTarget(inventory, mirror, file.path, call.request.specifier);
        summary.compared++;
        if (!isDeepStrictEqual(candidate, reference)) summary.disagreements++;
        if (candidate.status === "resolved") {
          summary.resolved++;
          tally(summary.via, candidate.via);
        } else summary.missing++;
        return { ...call, candidate, reference };
      });
    }
  });
  return { summary, files, targets };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [typescript, root, sourcePin, targetPin, writtenPath, bindingsPath, output, ...extra] = process.argv.slice(2);
  const validPin = (value) => /^[a-f0-9]{64}$/u.test(value);
  assert.ok(typescript && root && validPin(sourcePin) && validPin(targetPin) && writtenPath && bindingsPath && output && !extra.length,
    "Usage: node compare_javascript_commonjs_relative_targets.mjs TYPESCRIPT_DIR SOURCE_ROOT OCCURRENCE_SHA256 TARGET_SHA256 WRITTEN_JSON BINDINGS_JSON OUTPUT_JSON");
  assertPinnedCommonJsNode();
  const ts = loadTypeScript(typescript);
  const written = readFileSync(writtenPath);
  const bindings = readFileSync(bindingsPath);
  const report = {
    schema: 1, projection: "javascript-commonjs-relative-targets",
    sourceManifestSha256: sourcePin, targetManifestSha256: targetPin,
    writtenReceiptSha256: createHash("sha256").update(written).digest("hex"),
    bindingReceiptSha256: createHash("sha256").update(bindings).digest("hex"),
    oracle: { name: "node", version: process.version, api: "createRequire(...).resolve" },
    scope: {
      requests: "relative paths from quoted one-argument calls whose identifier refers lexically to the CommonJS wrapper parameter",
      interpretation: "path lookup only, independent of runtime require values, module formats and module loading",
      lookup: "exact file, then .js, .json and .node suffixes in that order, then index files in the same order",
      mirror: "empty regular files for the pinned inventory; no project contents, symlinks or package configuration staged",
      exclusions: "bare, built-in, absolute, package and node_modules requests; root escapes, case variants and nonportable path spellings",
    },
    ...compareCorpus(ts, root, sourcePin, targetPin, JSON.parse(written), JSON.parse(bindings)),
  };
  writeFileAtomicSync(output, JSON.stringify(report, null, 2) + "\n");
  console.log(JSON.stringify(report.summary, null, 2));
  if (!report.summary.resolved || report.summary.disagreements) process.exitCode = 1;
}
