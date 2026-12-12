#!/usr/bin/env node

import { readFile, readdir } from "node:fs/promises";
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const DAY_MS = 24 * 60 * 60 * 1000;
const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

//: The workspace and its standalone native frontend probes.
const CARGO_LOCKS = [
  ["Cargo.lock"],
  ["explorations", "code-structure", "native-frontends", "Cargo.lock"],
];

const FRONTEND_REFERENCE_LOCKS = [
  ["explorations", "code-structure", "native-frontends", "references", "package-lock.json"],
  ["explorations", "code-structure", "native-frontends", "aligned-oxc-reference", "package-lock.json"],
];

//: Every uv lockfile in the repository, relative to ROOT.
//
// Auditing one of them is worse than auditing none, because the summary line then
// reports a clean Python surface while a whole environment goes unchecked. The
// benchmark environment carries its own cool-off policy in `explorations/benchmarks/uv.toml` and is
// as much a place a compromised release could land as the Python extension is.
const UV_LOCKS = [
  ["crates", "fdu-py", "uv.lock"],
  ["explorations/benchmarks", "uv.lock"],
];

function fail(message) {
  throw new Error(message);
}

function requiredString(value, label) {
  if (typeof value !== "string" || value.trim() === "") {
    fail(`${label} must be a non-empty string`);
  }
  return value;
}

function validDate(value, label) {
  const date = new Date(requiredString(value, label));
  if (Number.isNaN(date.getTime())) {
    fail(`${label} is not a valid timestamp`);
  }
  return date;
}

export function validateExceptions(exceptions) {
  if (!Array.isArray(exceptions)) {
    fail("exceptions must be an array");
  }
  const ids = new Set();
  for (const exception of exceptions) {
    for (const field of [
      "id",
      "ecosystem",
      "name",
      "version",
      "reason",
      "approvedBy",
      "approvedAt",
      "expiresAt",
      "followUp",
    ]) {
      requiredString(exception?.[field], `exception ${exception?.id ?? "<unknown>"}.${field}`);
    }
    if (ids.has(exception.id)) {
      fail(`duplicate exception id ${exception.id}`);
    }
    ids.add(exception.id);
    const approvedAt = validDate(exception.approvedAt, `exception ${exception.id}.approvedAt`);
    const expiresAt = validDate(exception.expiresAt, `exception ${exception.id}.expiresAt`);
    if (expiresAt <= approvedAt) {
      fail(`exception ${exception.id} must expire after approval`);
    }
  }
}

export function validateFirstParty(firstParty) {
  if (!Array.isArray(firstParty)) {
    fail("firstParty must be an array");
  }
  for (const entry of firstParty) {
    for (const field of ["ecosystem", "name", "reason", "approvedBy"]) {
      requiredString(entry?.[field], `firstParty ${entry?.name ?? "<unknown>"}.${field}`);
    }
    // Deliberately no version field: pinning one here would recreate the per-release
    // churn this list exists to remove.
    if ("version" in entry) {
      fail(`firstParty ${entry.name} must not pin a version`);
    }
    // A first-party npm package may be vendored as a Git submodule, built from source, while
    // a release is pending. It names the submodule and the repository it comes from, which
    // .gitmodules must match, and its own lockfile is then verified like this one.
    if ("vendored" in entry || "source" in entry) {
      const repository = typeof entry.source === "string" &&
        /^https:\/\/github\.com\/[a-zA-Z0-9-]+\/([a-zA-Z0-9_-][a-zA-Z0-9._-]*)\.git$/.exec(entry.source);
      if (!repository) {
        fail(`firstParty ${entry.name}.source must be the https URL of its GitHub repository`);
      }
      // npm package names can differ from repository names. The GitHub repository
      // basename determines the single permitted direct child of vendor/.
      if (entry.ecosystem !== "npm" || entry.vendored !== `vendor/${repository[1]}`) {
        fail(`firstParty ${entry.name}.vendored must be vendor/${repository[1]}, for an npm package`);
      }
    }
  }
}

//: The `file:` sources a package-lock.json installs from, which bypass the registry.
export function parseNpmVendored(text) {
  const lock = JSON.parse(text);
  const vendored = [];
  for (const [packagePath, record] of Object.entries(lock.packages ?? {})) {
    if (packagePath && record.resolved?.startsWith("file:")) {
      vendored.push({ name: packagePath.split("node_modules/").at(-1), resolved: record.resolved });
    }
  }
  return vendored;
}

//: Each `file:` source must be a first-party package vendored as a submodule from the
// repository its firstParty entry names. Returns the vendored directories, whose own
// lockfiles the caller verifies.
export function validateVendoredNpm(vendored, firstParty, gitmodulesText) {
  const submodules = new Map();
  let current = null;
  for (const line of gitmodulesText.split("\n")) {
    const header = line.match(/^\s*\[submodule "([^"]+)"\]\s*$/);
    if (header) {
      current = {};
      submodules.set(header[1], current);
      continue;
    }
    const setting = line.match(/^\s*(path|url)\s*=\s*(\S+)\s*$/);
    if (setting && current) {
      current[setting[1]] = setting[2];
    }
  }
  return vendored.map((item) => {
    const entry = firstParty.find(
      (candidate) => candidate.ecosystem === "npm" && candidate.name === item.name && candidate.vendored,
    );
    if (!entry || item.resolved !== `file:${entry.vendored}`) {
      fail(
        `npm package ${item.name} resolves to ${item.resolved}, outside the registry, ` +
          "and is not a vendored first-party package",
      );
    }
    const submodule = [...submodules.values()].find((candidate) => candidate.path === entry.vendored);
    if (!submodule || submodule.url !== entry.source) {
      fail(`${entry.vendored} must be a submodule of ${entry.source} in .gitmodules`);
    }
    return entry.vendored;
  });
}

//: Read the index, including a newly staged submodule update. A .gitmodules
// declaration on its own does not pin a Git object.
export function verifyVendoredGitlink(root, directory) {
  const record = execFileSync("git", ["ls-files", "--stage", "-z", "--", directory], { cwd: root, encoding: "utf8" });
  const [mode, revision, stageAndPath] = record.split(" ");
  if (mode !== "160000" || !/^[0-9a-f]{40}$/.test(revision) || stageAndPath !== `0\t${directory}\0`) {
    fail(`${directory} must be a pinned Git submodule in the index`);
  }
  const checkout = execFileSync("git", ["rev-parse", "HEAD"], { cwd: path.join(root, directory), encoding: "utf8" }).trim();
  if (revision !== checkout) {
    fail(`${directory} checkout ${checkout} differs from its pinned gitlink ${revision}`);
  }
}

export function assertAged(item, now, minimumAgeDays, exceptions, firstParty = []) {
  const publishedAt = new Date(item.publishedAt ?? "");
  if (Number.isNaN(publishedAt.getTime())) {
    fail(`${item.ecosystem} ${item.name}@${item.version} is missing a valid publication time`);
  }
  const cutoff = now.getTime() - minimumAgeDays * DAY_MS;
  if (publishedAt.getTime() <= cutoff) {
    return;
  }

  // A first-party package is exempt by identity rather than by version. The cool-off
  // exists so that a compromised upstream release is noticed by somebody else before
  // this repository takes it, and that argument does not apply to a package this
  // project's own authors publish — so requiring a fresh dated exception for every
  // patch release bought no safety and guaranteed the record would rot. This waives
  // release age only; integrity, tarball, and publication-time checks still run, which
  // is what SUPPLY-CHAIN-SECURITY.md means by never waiving provenance.
  validateFirstParty(firstParty);
  if (
    firstParty.some(
      (candidate) => candidate.ecosystem === item.ecosystem && candidate.name === item.name,
    )
  ) {
    return;
  }

  validateExceptions(exceptions);
  const exception = exceptions.find(
    (candidate) =>
      candidate.ecosystem === item.ecosystem &&
      candidate.name === item.name &&
      candidate.version === item.version,
  );
  if (exception && validDate(exception.expiresAt, `exception ${exception.id}.expiresAt`) > now) {
    return;
  }
  fail(
    `${item.ecosystem} ${item.name}@${item.version} has not cleared the ${minimumAgeDays}-day cool-off` +
      (exception ? `; exception ${exception.id} is expired` : ""),
  );
}

export function assertEqualProvenance(label, expected, actual) {
  requiredString(expected, `${label} expected value`);
  requiredString(actual, `${label} authoritative value`);
  if (expected !== actual) {
    fail(`${label} mismatch: locked ${expected}, authoritative ${actual}`);
  }
}

function assertEqualTimestamp(label, expected, actual) {
  const expectedDate = validDate(expected, `${label} locked value`);
  const actualDate = validDate(actual, `${label} authoritative value`);
  if (expectedDate.getTime() !== actualDate.getTime()) {
    fail(`${label} mismatch: locked ${expected}, authoritative ${actual}`);
  }
}

function packageBlocks(text) {
  return [...text.matchAll(/\[\[package\]\]\s*\n([\s\S]*?)(?=\n\[\[package\]\]|\s*$)/g)].map(
    (match) => match[1],
  );
}

function quotedField(block, name) {
  return block.match(new RegExp(`^${name} = "([^"]+)"`, "m"))?.[1];
}

const CRATES_IO_SOURCE = "registry+https://github.com/rust-lang/crates.io-index";

export function parseCargoLock(text) {
  if (!/^version = 4$/m.test(text)) {
    fail("Cargo.lock must use the reviewed version 4 format");
  }
  const packages = [];
  for (const block of packageBlocks(text)) {
    const sourceLine = block.match(/^\s*source\s*=\s*(.+)$/m)?.[1];
    if (sourceLine === undefined) {
      // Local workspace or path-only package without an external source.
      continue;
    }
    const name = requiredString(quotedField(block, "name"), "Cargo package name");
    const version = requiredString(quotedField(block, "version"), `Cargo package ${name} version`);
    const source = block.match(/^\s*source\s*=\s*"([^"]+)"/m)?.[1];
    if (source !== CRATES_IO_SOURCE) {
      fail(`Cargo package ${name}@${version} uses an unexpected source: ${source ?? sourceLine.trim()}`);
    }
    const checksum = quotedField(block, "checksum");
    if (!checksum) {
      fail(`Cargo package ${name}@${version} is missing a checksum`);
    }
    if (!/^[0-9a-f]{64}$/.test(checksum)) {
      fail(`Cargo package ${name}@${version} has an invalid checksum`);
    }
    packages.push({ name, version, checksum });
  }
  if (packages.length === 0) {
    fail("Cargo.lock contains no registry packages");
  }
  return packages;
}

export function parseNpmLock(text, { allowVendored = true } = {}) {
  let lock;
  try {
    lock = JSON.parse(text);
  } catch (error) {
    fail(`package-lock.json is not valid JSON: ${error.message}`);
  }
  if (lock.lockfileVersion !== 3 || typeof lock.packages !== "object" || lock.packages === null) {
    fail("package-lock.json must use lockfileVersion 3 with a packages inventory");
  }
  const packages = [];
  for (const [packagePath, record] of Object.entries(lock.packages)) {
    if (!packagePath) {
      // The workspace root "" entry.
      continue;
    }
    if (typeof record !== "object" || record === null) {
      fail(`npm package ${packagePath} must be an object`);
    }
    if (record.link) {
      fail(`npm package ${packagePath} is a local link outside the registry`);
    }
    if (typeof record.resolved !== "string" || record.resolved.trim() === "") {
      fail(`npm package ${packagePath} is missing a registry resolved URL`);
    }
    if (record.resolved.startsWith("file:")) {
      if (allowVendored) {
        // `file:` sources are held to the policy by validateVendoredNpm.
        continue;
      }
      fail(`npm package ${packagePath} resolves outside the registry: ${record.resolved}`);
    }
    if (!record.resolved.startsWith("https://registry.npmjs.org/")) {
      fail(`npm package ${packagePath} resolves outside the registry: ${record.resolved}`);
    }
    const name = packagePath.split("node_modules/").at(-1);
    const version = requiredString(record.version, `npm package ${name} version`);
    const integrity = requiredString(record.integrity, `npm package ${name}@${version} integrity`);
    if (!/^sha512-[A-Za-z0-9+/]+={0,2}$/.test(integrity)) {
      fail(`npm package ${name}@${version} has an invalid sha512 integrity`);
    }
    packages.push({ name, version, integrity, resolved: record.resolved });
  }
  if (packages.length === 0) {
    fail("package-lock.json contains no registry packages");
  }
  return packages;
}

export function parseUvLock(text) {
  if (!/^version = 1$/m.test(text) || !/^revision = 3$/m.test(text)) {
    fail("uv.lock must use the reviewed version 1 revision 3 format");
  }
  const packages = [];
  for (const block of packageBlocks(text)) {
    if (!/^source = \{ registry = "https:\/\/pypi\.org\/simple" \}$/m.test(block)) {
      continue;
    }
    const name = requiredString(quotedField(block, "name"), "Python package name");
    const version = requiredString(quotedField(block, "version"), `Python package ${name} version`);
    const artifacts = [];
    const artifactPattern =
      /\{\s*url = "([^"]+)"\s*,\s*hash = "([^"]+)"(?:\s*,\s*size = \d+)?(?:\s*,\s*upload-time = "([^"]+)")?\s*\}/g;
    for (const match of block.matchAll(artifactPattern)) {
      const [, url, hash, uploadTime] = match;
      if (!uploadTime) {
        fail(`Python package ${name}@${version} artifact is missing an upload time`);
      }
      if (!/^sha256:[0-9a-f]{64}$/.test(hash)) {
        fail(`Python package ${name}@${version} artifact has an invalid sha256 hash`);
      }
      if (!url.startsWith("https://files.pythonhosted.org/")) {
        fail(`Python package ${name}@${version} artifact is not hosted by PyPI`);
      }
      validDate(uploadTime, `Python package ${name}@${version} upload time`);
      artifacts.push({ url, hash, uploadTime });
    }
    if (artifacts.length === 0) {
      fail(`Python package ${name}@${version} has no hashed artifacts`);
    }
    packages.push({ name, version, artifacts });
  }
  if (packages.length === 0) {
    fail("uv.lock contains no PyPI packages");
  }
  return packages;
}

export function parseActionUses(workflows) {
  const actions = [];
  for (const workflow of workflows) {
    for (const match of workflow.text.matchAll(/^\s*-?\s*uses:\s*([^\s#]+).*$/gm)) {
      const target = match[1];
      if (target.startsWith("./")) {
        continue;
      }
      const at = target.lastIndexOf("@");
      const actionPath = at >= 0 ? target.slice(0, at) : target;
      const revision = at >= 0 ? target.slice(at + 1) : "";
      if (!/^[0-9a-f]{40}$/.test(revision)) {
        fail(`${workflow.path}: ${target} must pin an exact 40-character commit`);
      }
      const segments = actionPath.split("/");
      if (segments.length < 2) {
        fail(`${workflow.path}: ${target} is not a repository-backed action`);
      }
      actions.push({ path: workflow.path, repository: `${segments[0]}/${segments[1]}`, revision });
    }
  }
  return actions;
}

/**
 * The Swatinem/rust-cache commit the reviewed step shape was read against: v2.9.3.
 *
 * The shape leaves most inputs out and so takes this revision's defaults for them:
 * `cache-workspace-crates` and `cache-all-crates` false, `cache-targets` true,
 * `cache-provider` github, and `lookup-only` false. Its target cleanup keeps the build
 * scripts and libraries of every package outside the workspace and removes the workspace
 * crates'. It matches entries by package name, both cargo 1.97's `<package>-<hash>` and
 * the per-package directories of 1.100's `<profile>/build/<package>/<hash>/`, so it
 * relies on no dependency being named like a workspace package, which
 * scripts/target-owner.test.mjs checks. In the 1.100 layout it can drop a dependency's
 * superseded units only with the whole package directory, when the restore of an older
 * entry finds that directory a week old; the restore key carries every installed rustc,
 * so each pin move starts the cache empty. A new revision can change any of that while
 * no workflow line changes, so any other revision is refused: read the new revision's
 * `action.yml` and `src/cleanup.ts` before moving this pin together with the workflows'.
 */
export const RUST_CACHE_REVISION = "d1527c8f67ef9af357290475d4af4b0fab8f12e0";

/**
 * The `save-if` a Rust cache step in a pull-request workflow must carry, verbatim.
 *
 * `event_name` is part of it because a ref test alone is not enough: a
 * `pull_request_target` run reports the base branch as its ref while running for the
 * pull request.
 */
export const RUST_CACHE_SAVE_IF = "${{ github.event_name == 'push' && github.ref == 'refs/heads/main' }}";

/** The keys a Rust cache step may carry, and the action inputs reviewed for its `with:`. */
const RUST_CACHE_STEP_KEYS = ["name", "id", "uses", "with"];
const RUST_CACHE_INPUTS = ["key", "save-if", "cache-bin"];

/**
 * A block-mapping line the step reader can read: spaces for indentation, an optional `- `
 * opening a sequence item, an unquoted key, a colon, and then nothing or whitespace and a
 * value. A quoted key, a space before the colon, a merge key, and a tab in the indentation
 * do not match, so a line in any of those forms is refused rather than skipped.
 */
const STEP_ENTRY = /^( *)(- +)?([A-Za-z0-9_-]+):(?:[ \t](.*))?$/;

/** A `uses:` line in block style, the only form in which a Rust cache step is read. */
const BLOCK_USES = /^ *(?:- +)?uses: +\S/;

function ignorableLine(line) {
  return line.trim() === "" || /^\s*#/.test(line);
}

/**
 * The text of a one-line scalar, `null` for no value (nothing, or only a comment), or
 * `undefined` for anything else.
 *
 * A plain value may not start with a YAML indicator, so a block scalar (`|`, `>`), a flow
 * collection, an anchor, an alias, and a tag are all `undefined`. So are a quoted value
 * that does not close on its line and a double-quoted value with an escape, which can
 * spell a value no literal comparison sees.
 */
function oneLineScalar(raw) {
  const text = (raw ?? "").trim();
  if (text === "" || text.startsWith("#")) {
    return null;
  }
  const double = text.match(/^"([^"\\]*)"(?:\s+#.*)?$/);
  if (double) {
    return double[1];
  }
  const single = text.match(/^'((?:[^']|'')*)'(?:\s+#.*)?$/);
  if (single) {
    return single[1].replaceAll("''", "'");
  }
  if (/^[-?:,[\]{}#&*!|>'"%@`]/.test(text)) {
    return undefined;
  }
  const plain = text.replace(/\s+#.*$/, "");
  return /:(?:\s|$)/.test(plain) ? undefined : plain;
}

/**
 * The block-style step whose `uses:` line is at `index`: the index of its `- ` line and its
 * lines from there to the next line at or left of that dash. `undefined` when the `uses:`
 * line does not sit directly in such a step.
 *
 * Blank lines and comments never end the step, wherever their `#` stands: a comment at the
 * margin once ended it early and hid the input lines after it.
 */
function stepLines(lines, index) {
  const lead = (line) => {
    const [, indent, dash] = line.match(/^( *)(- +)?/);
    return { indent: indent.length, column: indent.length + (dash?.length ?? 0), dash: Boolean(dash) };
  };
  const uses = lead(lines[index]);
  let start = index;
  if (!uses.dash) {
    for (start = index - 1; ; start -= 1) {
      if (start < 0) {
        return undefined;
      }
      if (ignorableLine(lines[start])) {
        continue;
      }
      const line = lead(lines[start]);
      if (line.dash && line.indent < uses.column && line.column === uses.column) {
        break;
      }
      // An earlier key of the same step, or a line nested under one.
      if (line.indent > uses.column || (line.indent === uses.column && !line.dash)) {
        continue;
      }
      return undefined;
    }
  }
  const dashIndent = lead(lines[start]).indent;
  const block = [lines[start]];
  for (let next = start + 1; next < lines.length; next += 1) {
    if (!ignorableLine(lines[next]) && lead(lines[next]).indent <= dashIndent) {
      break;
    }
    block.push(lines[next]);
  }
  return { start, lines: block };
}

/**
 * Read a Rust cache step's keys and its `with:` inputs, refusing every line that is not
 * blank, a comment, a step key, or an input, each a plain unquoted key with a one-line
 * value at its mapping's indentation.
 */
function readRustCacheStep(workflowPath, block) {
  const refuse = (message) => fail(`${workflowPath}: Swatinem/rust-cache ${message}`);
  const step = new Map();
  let inputs;
  let stepColumn;
  let inputColumn;
  let inWith = false;
  for (const line of block) {
    if (ignorableLine(line)) {
      continue;
    }
    const entry = line.match(STEP_ENTRY);
    if (!entry) {
      refuse(`step line \`${line.trim()}\` is not a plain, unquoted key: value line`);
    }
    const [, indent, dash, key, rest] = entry;
    const column = indent.length + (dash?.length ?? 0);
    const misplaced = () => refuse(`step line \`${line.trim()}\` is neither a step key nor a with: input`);
    if (stepColumn === undefined) {
      stepColumn = column;
    } else if (dash) {
      misplaced();
    }
    let mapping;
    if (column === stepColumn) {
      if (!RUST_CACHE_STEP_KEYS.includes(key)) {
        refuse(`step key ${key} is outside the reviewed shape (${RUST_CACHE_STEP_KEYS.join(", ")})`);
      }
      mapping = step;
      inWith = key === "with";
    } else if (inWith && column > stepColumn && (inputColumn ?? column) === column) {
      if (!RUST_CACHE_INPUTS.includes(key)) {
        refuse(`input ${key} is outside the reviewed shape (${RUST_CACHE_INPUTS.join(", ")})`);
      }
      inputColumn = column;
      mapping = inputs;
    } else {
      misplaced();
    }
    if (mapping.has(key)) {
      refuse(`step repeats ${key}; YAML parsers disagree on which one counts`);
    }
    const value = oneLineScalar(rest);
    if (key === "with" && mapping === step) {
      if (value !== null) {
        refuse("with: must open a block mapping of inputs on the lines below it");
      }
      inputs = new Map();
    } else if (value === null || value === undefined) {
      refuse(
        `${key} must be a one-line plain or quoted value, not empty, a block scalar, a flow ` +
          "collection, an anchor, an alias, a tag, or an escaped string",
      );
    }
    mapping.set(key, value);
  }
  return { step, inputs };
}

/**
 * Accept a Rust build cache in a pull-request workflow only in the shape that keeps a push
 * to main its only writer.
 *
 * The cache holds compiled third-party build scripts and proc macros, which a later build
 * runs without re-deriving them from the lockfile's checksums, so whatever writes it runs
 * code in every job that restores it. Its only writer may therefore be a push to main,
 * which runs reviewed, merged code. GitHub confines a pull request's own writes to that
 * pull request, so the remaining requirement is that the step never saves outside a push
 * to main. The cache must also not carry `~/.cargo/bin`, which a restore would put on PATH
 * as installed tools, or the workspace crates, which would let a stale build of this
 * repository's own code stand in for the checkout.
 *
 * Every line of the step is read, and a line the reader cannot read is refused rather
 * than skipped: a quoted or spaced key, a block scalar, or a flow mapping is valid YAML
 * that GitHub reads as an input whatever a line reader makes of it. Any key outside the
 * reviewed shape is refused rather than judged. An expression can turn
 * `cache-workspace-crates` on where no literal test sees it, and `cache-directories`,
 * `workspaces`, and `cache-provider` change what is stored or where, so the reviewed
 * shape is the whole shape. Any other mention of rust-cache outside a comment, a
 * flow-style step among them, fails closed.
 */
function validateRustCacheSteps(workflowPath, text) {
  const lines = text.split("\n");
  const read = new Set();
  for (let index = 0; index < lines.length; index += 1) {
    if (ignorableLine(lines[index]) || !/rust-cache/i.test(lines[index]) || !BLOCK_USES.test(lines[index])) {
      continue;
    }
    const found = stepLines(lines, index);
    if (!found) {
      continue;
    }
    const { step, inputs } = readRustCacheStep(workflowPath, found.lines);
    if (step.get("uses").toLowerCase() !== `swatinem/rust-cache@${RUST_CACHE_REVISION}`) {
      fail(
        `${workflowPath}: Swatinem/rust-cache must pin the reviewed revision ${RUST_CACHE_REVISION} (v2.9.3); ` +
          "read the defaults RUST_CACHE_REVISION lists in a new revision before moving both",
      );
    }
    if (!inputs) {
      fail(
        `${workflowPath}: Swatinem/rust-cache step has no with: mapping, so the action's defaults apply, ` +
          "which save on every run and cache ~/.cargo/bin",
      );
    }
    if (inputs.get("save-if") !== RUST_CACHE_SAVE_IF) {
      fail(`${workflowPath}: Swatinem/rust-cache must save only on a push to main (save-if: ${RUST_CACHE_SAVE_IF})`);
    }
    if (inputs.get("cache-bin") !== "false") {
      fail(`${workflowPath}: Swatinem/rust-cache must not cache installed tools in ~/.cargo/bin (cache-bin: "false")`);
    }
    found.lines.forEach((_, offset) => read.add(found.start + offset));
  }
  lines.forEach((line, index) => {
    if (!read.has(index) && !ignorableLine(line) && /rust-cache/i.test(line)) {
      fail(
        `${workflowPath}: write each Swatinem/rust-cache step in block style, its uses: on a line of ` +
          "its own, so its inputs can be checked",
      );
    }
  });
}

/**
 * Whether a workflow restores or saves a reusable cache other than through a Rust cache
 * step: the cache action itself, a setup action's `cache:` input, or setup-uv's
 * `enable-cache` set to anything but false.
 */
function usesGeneralCache(text) {
  return (
    /uses:\s+["']?actions\/cache(?:\/|@)/i.test(text) ||
    /^\s+cache:\s*/m.test(text) ||
    /^\s+enable-cache:(?!\s*(?:false|"false"|'false')\s*(?:#.*)?$)/m.test(text)
  );
}

/**
 * Refuse every cache in a workflow without a pull_request trigger, such as release.yml.
 *
 * A run on main or on a tag can restore what the default branch saved, so a release build
 * that read the Rust cache would ship artifacts built with third-party build scripts and
 * proc macros that CI compiled, rather than ones built from the locked sources in that
 * run. No speed-up is worth that in a run that publishes, so such a workflow uses no cache.
 */
function validateNoCache(workflowPath, text) {
  const rustCache = text.split("\n").some((line) => !ignorableLine(line) && /rust-cache/i.test(line));
  if (rustCache || usesGeneralCache(text)) {
    fail(
      `${workflowPath}: a workflow without a pull_request trigger, such as a release, ` +
        "may not restore or save a cache",
    );
  }
  // GitHub enforces `cache-mode` with scoped cache tokens, so `none` refuses a cache that
  // a respelling could carry past the text rules above. A job's own `cache-mode` would
  // override it.
  if (!/^cache-mode: none[ \t]*(?:#.*)?$/m.test(text) || /^[ \t]+cache-mode:/m.test(text)) {
    fail(
      `${workflowPath}: a workflow without a pull_request trigger must set \`cache-mode: none\` ` +
        "at its top level, and no job may set another",
    );
  }
}

/**
 * The jobs of a workflow, each with its name and the text of its body.
 *
 * Every per-job rule reads a job's name at two spaces under `jobs:` and its keys at four,
 * so this reader refuses any other layout: a workflow written four spaces deep once
 * yielded no jobs here and so passed every per-job rule. It refuses a workflow whose
 * `jobs:` is not on a line of its own, appears twice, or holds no job; anything under
 * `jobs:` before the first job's name; a line at two spaces that is not an unquoted name
 * alone on its line; and a job whose first key is not at four spaces. A key at column 0
 * ends the jobs, so a top-level key written after them adds nothing to the last job.
 */
function workflowJobs(workflow) {
  const start = workflow.text.indexOf("\njobs:\n");
  if (start < 0) {
    fail(`${workflow.path}: write \`jobs:\` on a line of its own`);
  }
  if (workflow.text.includes("\njobs:", start + 1)) {
    fail(`${workflow.path}: write \`jobs:\` once`);
  }
  const layout = `${workflow.path}: indent each job's name two spaces under \`jobs:\` and its keys four`;
  const jobs = [];
  let currentJob;
  for (const line of workflow.text.slice(start + "\njobs:\n".length).split("\n")) {
    const header = line.match(/^ {2}([A-Za-z0-9_-]+):\s*$/);
    if (/^[^\s#]/.test(line)) {
      break;
    } else if (header) {
      currentJob = { name: header[1], body: "" };
      jobs.push(currentJob);
    } else if (/^ {2}[^\s#]/.test(line)) {
      fail(`${workflow.path}: write each job's name unquoted on a line of its own, not \`${line.trim()}\``);
    } else if (currentJob) {
      currentJob.body += `${line}\n`;
    } else if (!ignorableLine(line)) {
      fail(layout);
    }
  }
  if (jobs.length === 0) {
    fail(`${layout}; found no job`);
  }
  for (const job of jobs) {
    const firstKey = job.body.split("\n").find((line) => !ignorableLine(line));
    if (!/^ {4}\S/.test(firstKey ?? "")) {
      fail(`${layout}, which job ${job.name} does not`);
    }
  }
  return jobs;
}

/** The target of a job that calls a reusable workflow, or `undefined` for any other job. */
function reusableWorkflowCall(job) {
  return job.body.match(/^ {4}uses:[ \t]*(\S*)/m)?.[1];
}

/**
 * Require a job-level `timeout-minutes` on every job of every workflow, a release's
 * included. Without one, a hung job holds its runner for GitHub's six-hour default, as a
 * supply-chain job did on 2026-11-30. The value comes from measured durations, which
 * each workflow records beside it; this checks only that one is set. A step's timeout is
 * not the job's.
 *
 * A job that calls a reusable workflow is the one exception. GitHub's "Supported keywords
 * for jobs that call a reusable workflow" omits `timeout-minutes`, so such a job may not
 * set one, and the called workflow's own jobs carry them. That holds only for a workflow
 * this check reads, so a call must name one of `workflowPaths` as `./.github/workflows/`.
 */
function validateJobTimeouts(workflowPath, jobs, workflowPaths) {
  for (const job of jobs) {
    const call = reusableWorkflowCall(job);
    if (call !== undefined) {
      const called = call.match(/^\.\/(\.github\/workflows\/[\w.-]+\.ya?ml)$/)?.[1];
      if (!called || !workflowPaths.has(called)) {
        fail(
          `${workflowPath}: job ${job.name} may call only a workflow in this repository's ` +
            ".github/workflows, whose jobs this check reads",
        );
      }
      if (/^ {4}timeout-minutes:/m.test(job.body)) {
        fail(
          `${workflowPath}: job ${job.name} calls a reusable workflow, where GitHub allows no ` +
            "timeout-minutes; set them on the called workflow's jobs",
        );
      }
    } else if (!/^ {4}timeout-minutes: +[1-9]\d*[ \t]*(?:#.*)?$/m.test(job.body)) {
      fail(`${workflowPath}: job ${job.name} must set a timeout-minutes measured from its run times`);
    }
  }
}

const NPM_CI_EXACT_COMMANDS = new Set([
  "ci",
  "clean-install",
  "ic",
  "cit",
  "install-clean",
  "isntall-clean",
  "clean-install-test",
  "install-ci-test",
  "sit",
  "si",
]);

/**
 * Whether `token` resolves to npm's `ci` or `install-ci-test` command, including
 * camelCase spellings (`cleanInstall`, `installCiTest`) and unambiguous abbreviations
 * (`clean-install*`, `install-cl*`, `install-ci*`, `isntall-*`).
 */
function isNpmCiCommand(token) {
  if (!token || token.startsWith("-")) {
    return false;
  }
  const normalized = token.replace(/([A-Z])/g, (letter) => `-${letter.toLowerCase()}`);
  if (NPM_CI_EXACT_COMMANDS.has(normalized)) {
    return true;
  }
  return (
    ("clean-install-test".startsWith(normalized) && normalized.startsWith("clean-install")) ||
    ("install-clean".startsWith(normalized) && normalized.startsWith("install-cl")) ||
    ("install-ci-test".startsWith(normalized) && normalized.startsWith("install-ci")) ||
    ("isntall-clean".startsWith(normalized) && normalized.startsWith("isntall-"))
  );
}

/** In nopt, two or more dashes (`--`, `---`, ...) terminate option parsing. */
const NPM_TERMINATOR = /^-{2,}$/;

/** Explicitly reviewed npm options that consume one separate argument (or inline `=value`). */
const NPM_VALUE_OPTIONS = new Set([
  "--prefix",
  "-C",
  "--userconfig",
  "--cache",
  "--workspace",
  "-w",
]);

/** Explicitly reviewed pure-Boolean npm flags safe for CI (consume only `true`/`false`). */
const NPM_BOOLEAN_OPTIONS = new Set([
  "--no-audit",
  "--audit",
  "--no-fund",
  "--fund",
  "--prefer-offline",
  "--no-prefer-offline",
  "--offline",
  "--no-offline",
  "--prefer-online",
  "--no-prefer-online",
  "--no-progress",
  "--progress",
  "--include-workspace-root",
  "--no-include-workspace-root",
]);

/** Explicitly reviewed zero-argument loglevel shorthands (never consume a following token). */
const NPM_ZERO_ARG_FLAGS = new Set(["--silent", "--quiet", "--verbose"]);

const RAW_NPM_TOKEN_PATTERN = /(?:^|[\s/\\("'`;|&])npm(?:\.cmd)?(?:$|[\s"'`;|&)])/;

function isNpmExecutable(token) {
  return (
    token === "npm" ||
    token.endsWith("/npm") ||
    token.endsWith("\\npm") ||
    token === "npm.cmd" ||
    token.endsWith("/npm.cmd") ||
    token.endsWith("\\npm.cmd")
  );
}

/**
 * Whether `flagPart` (the portion before any `=`) maps to npm's `ignore-scripts`
 * option under nopt's dash stripping, case-insensitive repeated `no-` prefix stripping,
 * and unambiguous abbreviation (`ig`..`ignore-scripts`, the only npm option starting
 * with `ig`).
 */
function isIgnoreScriptsFamily(flagPart) {
  if (!flagPart.startsWith("-") || flagPart === "-" || NPM_TERMINATOR.test(flagPart)) {
    return false;
  }
  let name = flagPart.replace(/^-+/, "").toLowerCase();
  while (name.startsWith("no-")) {
    name = name.slice(3);
  }
  return name.length >= 2 && "ignore-scripts".startsWith(name);
}

function stripShellComment(rawLine) {
  let quote = null;
  for (let i = 0; i < rawLine.length; i += 1) {
    const ch = rawLine[i];
    if (quote === "'") {
      if (ch === "'") {
        quote = null;
      }
    } else if (quote === "$'") {
      if (ch === "\\") {
        i += 1;
      } else if (ch === "'") {
        quote = null;
      }
    } else if (quote === '"') {
      if (ch === "\\") {
        i += 1;
      } else if (ch === '"') {
        quote = null;
      }
    } else if (ch === "\\") {
      i += 1;
    } else if (ch === "$" && (rawLine[i + 1] === "'" || rawLine[i + 1] === '"')) {
      quote = rawLine[i + 1] === "'" ? "$'" : '"';
      i += 1;
    } else if (ch === "'" || ch === '"') {
      quote = ch;
    } else if (ch === "#" && (i === 0 || /[\s;|&(]/.test(rawLine[i - 1]))) {
      return rawLine.slice(0, i);
    }
  }
  return rawLine;
}

/**
 * Decode one bash ANSI-C `$'...'` backslash escape starting at the character after `\`.
 * Returns `{ text, advance }` where `advance` is the number of characters consumed
 * beyond the backslash itself.
 */
function decodeAnsiCEscape(line, escIndex) {
  const esc = line[escIndex];
  const simple = {
    a: "\x07",
    b: "\b",
    e: "\x1b",
    E: "\x1b",
    f: "\f",
    n: "\n",
    r: "\r",
    t: "\t",
    v: "\v",
    "\\": "\\",
    "'": "'",
    '"': '"',
    "?": "?",
  };
  if (Object.hasOwn(simple, esc)) {
    return { text: simple[esc], advance: 1 };
  }
  if (esc === "x") {
    const hex = /^[0-9a-fA-F]{1,2}/.exec(line.slice(escIndex + 1));
    if (hex) {
      return { text: String.fromCharCode(Number.parseInt(hex[0], 16)), advance: 1 + hex[0].length };
    }
  }
  if (esc === "u" || esc === "U") {
    const pattern = esc === "u" ? /^[0-9a-fA-F]{1,4}/ : /^[0-9a-fA-F]{1,8}/;
    const hex = pattern.exec(line.slice(escIndex + 1));
    if (hex) {
      const code = Number.parseInt(hex[0], 16);
      if (code <= 0x10ffff) {
        return { text: String.fromCodePoint(code), advance: 1 + hex[0].length };
      }
    }
  }
  if (esc >= "0" && esc <= "7") {
    const oct = /^[0-7]{1,3}/.exec(line.slice(escIndex));
    if (oct) {
      return { text: String.fromCharCode(Number.parseInt(oct[0], 8) & 0xff), advance: oct[0].length };
    }
  }
  if (esc === "c" && escIndex + 1 < line.length) {
    const ctrl = line[escIndex + 1];
    return { text: String.fromCharCode(ctrl.toUpperCase().charCodeAt(0) ^ 0x40), advance: 2 };
  }
  return { text: `\\${esc}`, advance: 1 };
}

/**
 * Split one logical shell line into command segments and shell-unescaped tokens.
 *
 * Handles single quotes, double quotes, backslash escapes, command separators
 * (`&&`, `||`, `;`, `|`, `&`), subshell grouping `( ... )`, and command substitutions
 * `$( ... )` / backticks so quoted values with whitespace stay intact while nested or
 * grouped `npm` commands become their own inspected segments.
 */
function tokenizeShellSegments(line) {
  const segments = [];
  const stack = [];
  let tokens = [];
  let current = "";
  let inToken = false;
  let quote = null;
  let unclosedQuote = false;
  let segmentStart = 0;

  const pushToken = () => {
    if (inToken) {
      tokens.push(current);
      current = "";
      inToken = false;
    }
  };

  const pushSegment = (endIndex) => {
    pushToken();
    if (tokens.length > 0 || unclosedQuote) {
      segments.push({
        tokens,
        unclosedQuote,
        raw: line.slice(segmentStart, endIndex),
      });
      tokens = [];
      unclosedQuote = false;
    }
    segmentStart = endIndex;
  };

  const pushFrame = (kind, startIndex) => {
    stack.push({ kind, tokens, current, inToken, quote, unclosedQuote, segmentStart });
    tokens = [];
    current = "";
    inToken = false;
    quote = null;
    unclosedQuote = false;
    segmentStart = startIndex;
  };

  const popFrame = (endIndex, placeholder) => {
    pushSegment(endIndex);
    const parent = stack.pop();
    tokens = parent.tokens;
    current = parent.current;
    inToken = parent.inToken;
    quote = parent.quote;
    unclosedQuote = parent.unclosedQuote;
    segmentStart = parent.segmentStart;
    if (placeholder !== undefined) {
      current += placeholder;
      inToken = true;
    }
  };

  for (let i = 0; i < line.length; i += 1) {
    const ch = line[i];
    const next = line[i + 1];

    if (quote === "'") {
      if (ch === "'") {
        quote = null;
      } else {
        current += ch;
      }
      continue;
    }

    if (quote === "$'") {
      if (ch === "'") {
        quote = null;
      } else if (ch === "\\" && i + 1 < line.length) {
        const decoded = decodeAnsiCEscape(line, i + 1);
        current += decoded.text;
        i += decoded.advance;
      } else {
        current += ch;
      }
      continue;
    }

    if (quote === '"') {
      if (ch === '"') {
        quote = null;
      } else if (ch === "\\" && i + 1 < line.length) {
        if (next === '"' || next === "\\" || next === "$" || next === "`") {
          current += next;
          i += 1;
        } else {
          current += ch;
        }
      } else if (ch === "$" && next === "(") {
        pushFrame("subst", i + 2);
        i += 1;
      } else if (ch === "`") {
        if (stack.at(-1)?.kind === "backtick") {
          popFrame(i, "`...`");
        } else {
          pushFrame("backtick", i + 1);
        }
      } else {
        current += ch;
      }
      continue;
    }

    if (ch === "$" && (next === "'" || next === '"')) {
      quote = next === "'" ? "$'" : '"';
      inToken = true;
      i += 1;
      continue;
    }
    if (ch === "'" || ch === '"') {
      quote = ch;
      inToken = true;
      continue;
    }
    if (ch === "\\") {
      inToken = true;
      if (i + 1 < line.length) {
        current += next;
        i += 1;
      } else {
        current += ch;
      }
      continue;
    }
    if (ch === "$" && next === "(") {
      pushFrame("subst", i + 2);
      i += 1;
      continue;
    }
    if (ch === "`") {
      if (stack.at(-1)?.kind === "backtick") {
        popFrame(i, "`...`");
      } else {
        pushFrame("backtick", i + 1);
      }
      continue;
    }
    if (ch === "(") {
      if (stack.length > 0) {
        pushFrame("paren", i + 1);
      } else {
        pushSegment(i);
        segmentStart = i + 1;
      }
      continue;
    }
    if (ch === ")") {
      const top = stack.at(-1);
      if (top?.kind === "subst") {
        popFrame(i, "$(...)");
      } else if (top?.kind === "paren") {
        popFrame(i, undefined);
      } else {
        pushSegment(i);
        segmentStart = i + 1;
      }
      continue;
    }
    if (ch === "&" && next === "&") {
      pushSegment(i);
      i += 1;
      segmentStart = i + 1;
      continue;
    }
    if (ch === "|" && next === "|") {
      pushSegment(i);
      i += 1;
      segmentStart = i + 1;
      continue;
    }
    if (ch === ";" || ch === "|" || ch === "&") {
      pushSegment(i);
      segmentStart = i + 1;
      continue;
    }
    if (ch === " " || ch === "\t" || ch === "\r" || ch === "\n") {
      pushToken();
      continue;
    }
    current += ch;
    inToken = true;
  }

  if (quote !== null) {
    unclosedQuote = true;
  }
  pushSegment(line.length);
  while (stack.length > 0) {
    const parent = stack.pop();
    tokens = parent.tokens;
    current = parent.current;
    inToken = parent.inToken;
    quote = parent.quote;
    unclosedQuote = true;
    segmentStart = parent.segmentStart;
    pushSegment(line.length);
  }
  return segments;
}

function checkNpmCiSegment(workflowPath, { tokens, unclosedQuote, raw }) {
  if (unclosedQuote && (tokens.some(isNpmExecutable) || RAW_NPM_TOKEN_PATTERN.test(raw))) {
    fail(`${workflowPath}: npm ci must explicitly disable lifecycle scripts (unclosed quote in npm command)`);
  }

  for (let i = 0; i < tokens.length; i += 1) {
    if (!isNpmExecutable(tokens[i])) {
      continue;
    }

    const args = tokens.slice(i + 1).map((token) => ({ token, maybeSwallowed: false }));
    const tokenAt = (index) => args[index]?.token;
    let subcommand;
    let isCiInvocation = false;
    let ambiguousBeforeSubcommand = false;
    let maybeConsumed = false;
    let maybeTerminated = false;
    let disablesScripts = false;
    let unsafeScriptsState = false;

    const recordTerminator = (afterIndex) => {
      if (subcommand === undefined && afterIndex < args.length) {
        const afterToken = args[afterIndex].token;
        if (isNpmCiCommand(afterToken)) {
          isCiInvocation = true;
        }
        if (!ambiguousBeforeSubcommand) {
          subcommand = afterToken;
        }
      }
    };

    for (let j = 0; j < args.length; j += 1) {
      const { token, maybeSwallowed } = args[j];
      const swallowedByUnknown = maybeConsumed || maybeSwallowed;

      // In nopt, `/^-{2,}$/` terminates option parsing without terminating positional
      // argument parsing; the next token becomes the subcommand if none was set yet.
      // When a preceding unrecognized flag may have swallowed this token (directly or via
      // a spliced `=value`), record the terminator possibility without breaking out of
      // option scanning.
      if (NPM_TERMINATOR.test(token)) {
        if (swallowedByUnknown) {
          maybeTerminated = true;
          if (subcommand === undefined) {
            ambiguousBeforeSubcommand = true;
          }
          recordTerminator(j + 1);
          maybeConsumed = false;
          continue;
        }
        recordTerminator(j + 1);
        break;
      }

      if (!token.startsWith("-") || token === "-") {
        maybeConsumed = false;
        if (subcommand === undefined) {
          if (isNpmCiCommand(token)) {
            isCiInvocation = true;
          }
          if (!ambiguousBeforeSubcommand && !swallowedByUnknown) {
            subcommand = token;
          }
        }
        continue;
      }

      const eqIndex = token.indexOf("=");
      const hasEq = eqIndex !== -1;
      const flagPart = hasEq ? token.slice(0, eqIndex) : token;
      const eqValue = hasEq ? token.slice(eqIndex + 1) : undefined;

      if (isIgnoreScriptsFamily(flagPart)) {
        maybeConsumed = false;
        const activeOption = !swallowedByUnknown && !maybeTerminated;
        if (!hasEq && token === "--ignore-scripts") {
          if (tokenAt(j + 1) === "false") {
            unsafeScriptsState = true;
            if (activeOption) {
              j += 1;
            }
          } else {
            if (activeOption) {
              disablesScripts = true;
            }
            if (activeOption && tokenAt(j + 1) === "true") {
              j += 1;
            }
          }
        } else if (token === "--ignore-scripts=true") {
          if (activeOption) {
            disablesScripts = true;
          }
        } else {
          // Any other spelling in the ignore-scripts family (negated, abbreviated,
          // single/triple dash, mixed case, or non-true value) fails closed. Mirror
          // nopt by re-queuing a non-boolean `=value` so nested `=`-splicing or
          // `--no-ignore-scripts=--` is processed in order.
          unsafeScriptsState = true;
          if (
            !hasEq &&
            activeOption &&
            (tokenAt(j + 1) === "true" || tokenAt(j + 1) === "false")
          ) {
            j += 1;
          } else if (hasEq && eqValue !== "true" && eqValue !== "false") {
            args.splice(j + 1, 0, { token: eqValue, maybeSwallowed: swallowedByUnknown });
          }
        }
        continue;
      }

      if (NPM_VALUE_OPTIONS.has(flagPart)) {
        if (hasEq) {
          maybeConsumed = false;
          // In nopt, `--opt=--` splices into `["--opt", "--"]` and `--` terminates
          // option parsing without being consumed as `--opt`'s value. When a preceding
          // unrecognized flag may have swallowed this whole token, record the terminator
          // possibility without breaking out of option scanning.
          if (NPM_TERMINATOR.test(eqValue)) {
            if (swallowedByUnknown) {
              maybeTerminated = true;
              if (subcommand === undefined) {
                ambiguousBeforeSubcommand = true;
              }
              recordTerminator(j + 1);
            } else {
              recordTerminator(j + 1);
              break;
            }
          }
          continue;
        }
        if (swallowedByUnknown) {
          // A preceding unrecognized flag may have swallowed this option instead of
          // letting it consume `args[j + 1]`, or it may be active and consume it.
          // Stay fail-closed on both possibilities without skipping `args[j + 1]`.
          maybeConsumed = true;
          if (subcommand === undefined) {
            ambiguousBeforeSubcommand = true;
          }
          continue;
        }
        if (j + 1 < args.length && NPM_TERMINATOR.test(args[j + 1].token)) {
          recordTerminator(j + 2);
          break;
        }
        j += 1;
        continue;
      }

      if (NPM_ZERO_ARG_FLAGS.has(flagPart)) {
        maybeConsumed = false;
        // Shorthands like `--silent`/`--quiet`/`--verbose` expand to `["--loglevel", ...]`
        // and never consume a spliced `=value`, even `"true"` or `"false"`.
        if (hasEq) {
          args.splice(j + 1, 0, { token: eqValue, maybeSwallowed: swallowedByUnknown });
        }
        continue;
      }

      if (NPM_BOOLEAN_OPTIONS.has(flagPart)) {
        if (hasEq) {
          maybeConsumed = false;
          if (eqValue !== "true" && eqValue !== "false") {
            args.splice(j + 1, 0, { token: eqValue, maybeSwallowed: swallowedByUnknown });
          }
          continue;
        }
        maybeConsumed = false;
        if (
          !swallowedByUnknown &&
          !maybeTerminated &&
          (tokenAt(j + 1) === "true" || tokenAt(j + 1) === "false")
        ) {
          j += 1;
        }
        continue;
      }

      if (hasEq) {
        // Unrecognized flag with `=`: nopt splices `--flag=val` into `["--flag", "val"]`.
        // Re-queue any non-boolean `val` under `maybeConsumed = true` so we fail closed
        // whether npm treats `--flag` as value-taking (swallowing `--ignore-scripts`) or
        // boolean/shorthand (leaving `val` to be parsed recursively as a flag, terminator,
        // or subcommand). Because `eqValue.length < token.length`, splicing always
        // terminates.
        if (subcommand === undefined) {
          ambiguousBeforeSubcommand = true;
        }
        if (eqValue === "true" || eqValue === "false") {
          maybeConsumed = false;
        } else {
          maybeConsumed = true;
          args.splice(j + 1, 0, { token: eqValue, maybeSwallowed: true });
        }
        continue;
      }

      // Unrecognized flag without `=`: we do not know whether npm treats it as
      // value-taking or boolean, so fail closed in both directions.
      maybeConsumed = true;
      if (subcommand === undefined) {
        ambiguousBeforeSubcommand = true;
      }
    }

    if (isCiInvocation && (!disablesScripts || unsafeScriptsState)) {
      fail(`${workflowPath}: npm ci must explicitly disable lifecycle scripts`);
    }
  }
}

function foldYamlBlockScalar(body) {
  // YAML 1.2 folded scalar: fold single newlines between contiguous same-indent lines
  // into a space, while preserving blank lines (and more-indented lines) as newlines so
  // separate shell commands across blank lines never merge into one logical command.
  const out = [];
  let paragraph = [];
  const flush = () => {
    if (paragraph.length > 0) {
      out.push(paragraph.join(" "));
      paragraph = [];
    }
  };
  for (const line of body) {
    if (line === "") {
      flush();
      out.push("");
    } else if (/^[ \t]/.test(line)) {
      flush();
      out.push(line);
    } else {
      paragraph.push(line);
    }
  }
  flush();
  return out.join("\n");
}

/**
 * Require every `npm ci` invocation in a workflow — single-line `run:`, multi-line
 * `run: |` / `run: >` block scalars, or any non-comment fallback line — to disable
 * lifecycle scripts with `--ignore-scripts`.
 */
function validateNpmCiSteps(workflowPath, text) {
  const lines = text.split("\n");
  const checked = new Set();
  const checkCommand = (command) => {
    // Strip shell `#` comments per physical line BEFORE joining `\` continuations so a
    // comment ending in `\` never swallows the command on the following line.
    const logicalLines = [];
    let current = "";
    for (const rawLine of command.split(/\r?\n/)) {
      const withoutComment = stripShellComment(rawLine);
      if (/(?:^|[^\\])(?:\\\\)*\\$/.test(withoutComment)) {
        current += withoutComment.slice(0, -1);
      } else {
        logicalLines.push(`${current}${withoutComment}`);
        current = "";
      }
    }
    if (current !== "") {
      logicalLines.push(current);
    }
    for (const logicalLine of logicalLines) {
      for (const segment of tokenizeShellSegments(logicalLine)) {
        checkNpmCiSegment(workflowPath, segment);
      }
    }
  };

  for (let index = 0; index < lines.length; index += 1) {
    const match = lines[index].match(/^( *)(- +)?run:[ \t]*(.*)$/);
    if (!match) {
      continue;
    }
    checked.add(index);
    const [, indent, , rest] = match;
    const trimmed = rest.trim();
    const blockHeader = /^([|>])(?:[-+]?\d*|\d*[-+]?)(?:\s+#.*)?$/.exec(trimmed);
    if (!blockHeader) {
      const scalar = oneLineScalar(rest);
      if (scalar === undefined && /^["']/.test(trimmed) && /npm/i.test(trimmed)) {
        fail(
          `${workflowPath}: npm ci must explicitly disable lifecycle scripts ` +
            "(avoid YAML escapes in single-line run:)",
        );
      }
      checkCommand(typeof scalar === "string" ? scalar : trimmed);
      continue;
    }
    const folded = blockHeader[1] === ">";
    const minIndent = indent.length + 1;
    let contentIndent;
    const body = [];
    for (let next = index + 1; next < lines.length; next += 1) {
      const line = lines[next];
      if (line.trim() === "") {
        body.push("");
        checked.add(next);
        continue;
      }
      const lineIndent = line.match(/^ */)[0].length;
      if (contentIndent === undefined) {
        if (lineIndent < minIndent) {
          break;
        }
        contentIndent = lineIndent;
      } else if (lineIndent < contentIndent) {
        break;
      }
      body.push(line.slice(contentIndent));
      checked.add(next);
    }
    checkCommand(folded ? foldYamlBlockScalar(body) : body.join("\n"));
  }

  for (let index = 0; index < lines.length; index += 1) {
    if (checked.has(index) || ignorableLine(lines[index])) {
      continue;
    }
    if (/^\s*(?:- +)?name:/.test(lines[index])) {
      continue;
    }
    checkCommand(lines[index]);
  }
}

export function validateWorkflowSecurity(workflows) {
  const workflowPaths = new Set(workflows.map((workflow) => workflow.path));
  for (const workflow of workflows) {
    const { text } = workflow;
    if (!/^\s{2}pull_request:\s*$/m.test(text)) {
      validateNoCache(workflow.path, text);
      validateNpmCiSteps(workflow.path, text);
      validateJobTimeouts(workflow.path, workflowJobs(workflow), workflowPaths);
      continue;
    }
    const permissionBlock = text.match(/^permissions:\s*\n((?: {2}[^\n]+\n)+)/m)?.[1];
    const permissions = permissionBlock
      ?.trim()
      .split("\n")
      .map((line) => line.trim())
      .filter(Boolean);
    if (!permissions || permissions.length !== 1 || permissions[0] !== "contents: read") {
      fail(`${workflow.path}: pull-request workflows must grant only contents: read`);
    }
    if (usesGeneralCache(text)) {
      fail(`${workflow.path}: reusable cache writes are forbidden in pull-request jobs`);
    }
    validateRustCacheSteps(workflow.path, text);
    validateNpmCiSteps(workflow.path, text);

    const lines = text.split("\n");
    for (let index = 0; index < lines.length; index += 1) {
      if (!lines[index].includes("uses: actions/checkout@")) {
        continue;
      }
      const indent = lines[index].match(/^\s*/)[0].length;
      const block = [lines[index]];
      for (let next = index + 1; next < lines.length; next += 1) {
        const nextIndent = lines[next].match(/^\s*/)[0].length;
        if (lines[next].trim() && nextIndent <= indent) {
          break;
        }
        block.push(lines[next]);
      }
      if (!block.join("\n").includes("persist-credentials: false")) {
        fail(`${workflow.path}: checkout must set persist-credentials: false`);
      }
    }

    const jobs = workflowJobs(workflow);
    const supplyChain = jobs.find((job) => job.name === "supply-chain")?.body;
    if (
      !supplyChain?.includes("node --test scripts/check-supply-chain.test.mjs") ||
      !supplyChain.includes("node scripts/check-supply-chain.mjs")
    ) {
      fail(`${workflow.path}: supply-chain job must test and run the provenance gate`);
    }
    if (
      !/GITHUB_TOKEN:\s*\$\{\{\s*(?:github\.token|secrets\.GITHUB_TOKEN)\s*\}\}/.test(
        supplyChain,
      )
    ) {
      fail(`${workflow.path}: supply-chain job must authenticate with the least-privilege workflow token`);
    }
    for (const job of jobs) {
      // The rules above read this file alone, and a called workflow's jobs would run
      // under none of them.
      if (reusableWorkflowCall(job) !== undefined) {
        fail(
          `${workflow.path}: job ${job.name} calls a reusable workflow, which the pull-request ` +
            "rules would not read",
        );
      }
      if (job.name !== "supply-chain" && !/^ {4}needs:\s*supply-chain\s*$/m.test(job.body)) {
        fail(`${workflow.path}: job ${job.name} must wait for the supply-chain gate`);
      }
    }
    validateJobTimeouts(workflow.path, jobs, workflowPaths);
  }
}

/**
 * Require every workflow step that runs the supply-chain tests to run exactly the files
 * `npm run test:supply-chain` runs, which is what `make supply-chain` runs.
 *
 * Each provenance job repeats that list as its own `node --test` line, and a file added
 * to package.json alone is then tested on every developer machine and in no workflow, as
 * scripts/cargo-target.test.mjs was. Order does not matter; membership does.
 */
export function validateSupplyChainTestLists(packageText, workflows) {
  const script = JSON.parse(packageText).scripts?.["test:supply-chain"];
  if (typeof script !== "string" || !/^node --test(?:\s+[\w./-]+)+$/.test(script)) {
    fail('package.json: "test:supply-chain" must be a single node --test command');
  }
  const files = (command) => command.trim().split(/\s+/).slice(2).sort().join(" ");
  const expected = files(script);
  for (const workflow of workflows) {
    const steps = workflow.text.matchAll(
      /^\s*-?\s*run:\s*(node --test scripts\/check-supply-chain\.test\.mjs\b.*)$/gm,
    );
    for (const [, command] of steps) {
      if (files(command) !== expected) {
        fail(
          `${workflow.path}: the supply-chain tests must be the files npm run test:supply-chain runs: ` +
            script.replace(/^node --test\s+/, ""),
        );
      }
    }
  }
}

const delay = (milliseconds) => new Promise((resolve) => setTimeout(resolve, milliseconds));

export async function fetchWithRetry(url, headers, fetchImpl = fetch, wait = delay) {
  let lastError;
  for (let attempt = 1; attempt <= 3; attempt += 1) {
    let response;
    try {
      response = await fetchImpl(url, { headers, signal: AbortSignal.timeout(20_000) });
    } catch (error) {
      lastError = error;
    }

    if (response?.ok) {
      return response;
    }
    if (response && response.status !== 429 && response.status < 500) {
      fail(`provenance request failed (${response.status}): ${url}`);
    }
    if (response) {
      lastError = new Error(`HTTP ${response.status}`);
    }
    if (attempt < 3) {
      await wait(250 * attempt);
    }
  }
  fail(`provenance request failed after 3 attempts (${lastError?.message ?? "unknown error"}): ${url}`);
}

export function selectGithubToken(environment, localCredential = "") {
  for (const candidate of [environment.GITHUB_TOKEN, environment.GH_TOKEN, localCredential]) {
    if (typeof candidate === "string" && candidate.trim() !== "") {
      return candidate.trim();
    }
  }
  return undefined;
}

let discoveredGithubToken;

function githubToken() {
  if (discoveredGithubToken !== undefined) {
    return discoveredGithubToken || undefined;
  }

  let localCredential = "";
  if (!selectGithubToken(process.env)) {
    try {
      // Use the already authenticated GitHub CLI for local gates. execFileSync does
      // not invoke a shell, and neither the credential nor stderr is ever printed.
      localCredential = execFileSync("gh", ["auth", "token"], {
        encoding: "utf8",
        stdio: ["ignore", "pipe", "ignore"],
        timeout: 5_000,
      });
    } catch {
      // An unauthenticated request remains a valid fallback while GitHub's public
      // quota is available; exhaustion still fails closed in fetchWithRetry.
    }
  }
  discoveredGithubToken = selectGithubToken(process.env, localCredential) ?? null;
  return discoveredGithubToken || undefined;
}

async function fetchJson(url) {
  const headers = { Accept: "application/json", "User-Agent": "fdu-supply-chain-check" };
  const token = url.startsWith("https://api.github.com/") ? githubToken() : undefined;
  if (token) {
    headers.Authorization = `Bearer ${token}`;
    headers["X-GitHub-Api-Version"] = "2022-11-28";
  }
  const response = await fetchWithRetry(url, headers);
  return response.json();
}

async function fetchBuffer(url) {
  const response = await fetchWithRetry(url, { "User-Agent": "fdu-supply-chain-check" });
  return Buffer.from(await response.arrayBuffer());
}

async function mapLimit(items, limit, callback) {
  const results = new Array(items.length);
  let next = 0;
  async function worker() {
    while (next < items.length) {
      const index = next;
      next += 1;
      results[index] = await callback(items[index]);
    }
  }
  await Promise.all(Array.from({ length: Math.min(limit, items.length) }, () => worker()));
  return results;
}

async function verifyCargo(packages, context) {
  await mapLimit(packages, 8, async (item) => {
    const metadata = await fetchJson(
      `https://crates.io/api/v1/crates/${encodeURIComponent(item.name)}/${encodeURIComponent(item.version)}`,
    );
    const version = metadata.version;
    if (!version || version.num !== item.version || version.yanked) {
      fail(`Cargo package ${item.name}@${item.version} is absent or yanked`);
    }
    assertEqualProvenance(`Cargo ${item.name}@${item.version} checksum`, item.checksum, version.checksum);
    assertAged(
      { ecosystem: "cargo", name: item.name, version: item.version, publishedAt: version.created_at },
      context.now,
      context.minimumAgeDays,
      context.exceptions,
      context.firstParty,
    );
  });
}

async function verifyNpm(packages, context) {
  await mapLimit(packages, 8, async (item) => {
    const metadata = await fetchJson(`https://registry.npmjs.org/${encodeURIComponent(item.name)}`);
    const version = metadata.versions?.[item.version];
    if (!version) {
      fail(`npm package ${item.name}@${item.version} is absent from the registry`);
    }
    assertEqualProvenance(`npm ${item.name}@${item.version} integrity`, item.integrity, version.dist?.integrity);
    assertEqualProvenance(`npm ${item.name}@${item.version} tarball`, item.resolved, version.dist?.tarball);
    assertAged(
      { ecosystem: "npm", name: item.name, version: item.version, publishedAt: metadata.time?.[item.version] },
      context.now,
      context.minimumAgeDays,
      context.exceptions,
      context.firstParty,
    );
  });
}

async function verifyPython(packages, context) {
  await mapLimit(packages, 4, async (item) => {
    const metadata = await fetchJson(
      `https://pypi.org/pypi/${encodeURIComponent(item.name)}/${encodeURIComponent(item.version)}/json`,
    );
    for (const artifact of item.artifacts) {
      const remote = metadata.urls?.find((candidate) => candidate.url === artifact.url);
      if (!remote || remote.yanked) {
        fail(`Python artifact is absent or yanked: ${artifact.url}`);
      }
      assertEqualProvenance(
        `Python ${item.name}@${item.version} artifact hash`,
        artifact.hash,
        `sha256:${remote.digests?.sha256 ?? ""}`,
      );
      assertEqualTimestamp(
        `Python ${item.name}@${item.version} upload time`,
        artifact.uploadTime,
        remote.upload_time_iso_8601,
      );
      assertAged(
        {
          ecosystem: "pypi",
          name: item.name,
          version: item.version,
          publishedAt: remote.upload_time_iso_8601,
        },
        context.now,
        context.minimumAgeDays,
        context.exceptions,
        context.firstParty,
      );
    }
  });
}

async function workflowFiles(root) {
  const directory = path.join(root, ".github", "workflows");
  const names = await readdir(directory);
  return Promise.all(
    names
      .filter((name) => name.endsWith(".yml") || name.endsWith(".yaml"))
      .map(async (name) => ({
        path: path.posix.join(".github", "workflows", name),
        text: await readFile(path.join(directory, name), "utf8"),
      })),
  );
}

//: Select the shell scripts from one NUL-separated `git ls-files` listing.
//
// Split out from the git call so the selection rule is testable without a repository.
export function selectShellFiles(lsFilesOutput) {
  return lsFilesOutput.split("\0").filter((entry) => entry.endsWith(".sh"));
}

/**
 * Every shell script the repository tracks under `relativeDirectories`.
 *
 * This reads the git index rather than walking the filesystem. A walk scanned whatever
 * happened to be on disk, which on an agent host includes git worktrees under
 * `.claude/worktrees/`: files belonging to a different checkout, untracked here, and so
 * impossible to list in the bootstrap inventory. The gate then failed naming a hook this
 * repository does not own, which reads like a real supply-chain violation rather than a
 * scanning bug, and left no working local gate at all.
 *
 * The index is also the more faithful set to audit. The policy governs what is committed,
 * and a fresh checkout — what CI and a consumer actually get — contains exactly the
 * tracked files. `--cached` includes staged entries, so a new downloader is caught before
 * it lands rather than after.
 */
export async function shellFilesUnder(root, relativeDirectories) {
  const listing = execFileSync("git", ["ls-files", "-z", "--cached", "--", ...relativeDirectories], {
    cwd: root,
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
  });
  return Promise.all(
    selectShellFiles(listing).map(async (relativePath) => ({
      path: relativePath,
      text: await readFile(path.join(root, relativePath), "utf8"),
    })),
  );
}

export function validateDownloadScripts(files, inventoriedFiles) {
  for (const file of files) {
    if (/\b(?:curl|wget|npx|uvx)\b/.test(file.text) && !inventoriedFiles.has(file.path)) {
      fail(`${file.path} uses a download or package-execution primitive but is absent from the bootstrap inventory`);
    }
  }
}

/**
 * Verify one file pins `item` to its reviewed bootstrap version.
 *
 * The rule is that the exact version is declared in the repository and matches the
 * policy — not that it is spelled inside this particular file. tbd 0.7.x reads its
 * fallback from `.tbd/config.yml` at run time, so a literal-only rule would reject a
 * pin that is in fact tighter than before: the version now lives in one checked place
 * instead of being copied into four shell scripts that could drift apart.
 *
 * Indirection is therefore allowed only in the single shape the policy names, and only
 * after this function has confirmed the named source declares the pinned version. An
 * `npx` line that resolves through anything else, and `@latest` anywhere in the file,
 * still fail closed.
 */
export function validateBootstrapPin(filePath, text, item, versionSourceText = null) {
  const pinned = `${item.name}@${item.version}`;
  if (/@latest\b/.test(text)) {
    fail(`${filePath} must not resolve ${item.name} through @latest`);
  }

  // The version may be written inline, or read at run time from a committed file the
  // policy names. Indirection is only acceptable because that file is itself pinned and
  // checked here: what must stay true is that the exact version is declared in the
  // repository and matches the policy, not that it appears in this particular file.
  const source = item.versionSource;
  let indirect = null;
  if (source) {
    if (versionSourceText === null) {
      fail(`${filePath} declares a version source ${source.file} that could not be read`);
    }
    const declared = new RegExp(`^\\s*${source.key}\\s*:\\s*(\\S+)\\s*$`, "m").exec(versionSourceText);
    if (!declared) {
      fail(`${source.file} does not declare ${source.key} for bootstrap ${item.name}`);
    }
    if (declared[1] !== item.version) {
      fail(
        `${source.file} declares ${source.key} ${declared[1]}, but the bootstrap pin is ${pinned}`,
      );
    }
    indirect = new RegExp(`${escapeRegExp(item.name)}@\\$\\{?${escapeRegExp(source.variable)}\\}?`);
  }

  const hasLiteral = text.includes(pinned);
  const hasIndirect = indirect !== null && indirect.test(text);
  if (!hasLiteral && !hasIndirect) {
    fail(`${filePath} must use only the exact bootstrap ${pinned}`);
  }

  for (const line of text
    .split("\n")
    .filter((candidate) => !/^\s*#/.test(candidate) && /(?:^|[;&|(`{])\s*npx\s/.test(candidate))) {
    const literalLine = line.includes(pinned);
    const indirectLine = indirect !== null && indirect.test(line);
    if (!literalLine && !indirectLine) {
      fail(`${filePath} contains an unreviewed npx execution: ${line.trim()}`);
    }
  }
}

/**
 * Require each inventoried file to select exactly the Rust toolchains the policy lists
 * for it.
 *
 * A version string somewhere in the file is not a pin: the `# 1.100.0` comment beside a
 * SHA-pinned toolchain action survives a change to the `toolchain:` input it describes.
 * So the pins are read from the keys that select a toolchain, `channel` in a
 * rust-toolchain.toml and a `toolchain:` input in a workflow, and every one found must
 * be a version inventoried for that file, so one drifted job fails beside others that
 * still pin. `texts` maps each inventoried file to its contents.
 */
export function validateRustToolchainPins(rustToolchains, texts) {
  const inventoried = new Map();
  for (const item of rustToolchains) {
    for (const file of item.files) {
      inventoried.set(file, [...(inventoried.get(file) ?? []), item.version]);
    }
  }
  for (const [file, versions] of inventoried) {
    const key = file.endsWith(".toml")
      ? /^\s*channel\s*=\s*["']([^"']*)["']/gm
      : /\.ya?ml$/.test(file)
        ? /^\s*-?\s*toolchain\s*:\s*["']?([^"'\s#]*)/gm
        : fail(`${file}: Rust pins can be read only from a TOML toolchain file or a workflow`);
    const pins = [...texts[file].matchAll(key)].map((match) => match[1]);
    for (const pin of pins) {
      if (!versions.includes(pin)) {
        fail(`${file} pins Rust ${pin}, which the supply-chain policy does not inventory for it`);
      }
    }
    for (const version of versions) {
      if (!pins.includes(version)) {
        fail(`${file} does not pin Rust ${version}`);
      }
    }
  }
}

const RUST_DIST = "https://static.rust-lang.org/dist";

/**
 * Name the channel manifest of exactly the Rust toolchain `version` pins.
 *
 * The digest and the cool-off are facts about the manifest they were read from, so that
 * manifest has to be the pinned release's own. When the policy named it by a free-form
 * URL, moving `version` and every pin to 1.100.1 while the URL and digest still named
 * 1.100.0 passed: the check aged 1.100.0, and every build ran 1.100.1 inside its
 * cool-off. So the URL is a function of the version, and only the two forms whose
 * manifest never changes are accepted: a numbered release, and a beta named by its date.
 * `stable`, `beta`, and a bare `1.100` are rewritten in place by the next release.
 */
export function rustManifestUrl(version) {
  if (/^\d+\.\d+\.\d+$/.test(version)) {
    return `${RUST_DIST}/channel-rust-${version}.toml`;
  }
  const beta = /^beta-(\d{4}-\d{2}-\d{2})$/.exec(version);
  if (beta) {
    return `${RUST_DIST}/${beta[1]}/channel-rust-beta.toml`;
  }
  return fail(`Rust ${version} is neither a numbered release nor a dated beta, so no fixed manifest describes it`);
}

/**
 * Return a channel manifest's release date, once its own contents show it describes
 * `version`: a numbered release's rustc is that release, and a dated beta's is a beta
 * published that day. The digest proves the file is the one reviewed, not which release
 * that was.
 */
function rustManifestReleaseDate(version, text) {
  const date = /^date = "(\d{4}-\d{2}-\d{2})"$/m.exec(text)?.[1];
  if (!date) {
    fail(`the channel manifest for Rust ${version} has no release date`);
  }
  // The `version` under [pkg.rustc], not the first one in the file, which is cargo's.
  const lines = text.split("\n");
  const section = lines.indexOf("[pkg.rustc]");
  const end = lines.findIndex((line, index) => index > section && line.startsWith("["));
  const rustc =
    section < 0
      ? undefined
      : lines
          .slice(section + 1, end < 0 ? undefined : end)
          .map((line) => /^version = "([^"]+)"$/.exec(line)?.[1])
          .find(Boolean);
  if (!rustc) {
    fail(`the channel manifest for Rust ${version} names no rustc version`);
  }
  const release = rustc.split(" ")[0];
  const beta = /^beta-(\d{4}-\d{2}-\d{2})$/.exec(version);
  if (beta ? !/^\d+\.\d+\.\d+-beta(?:\.\d+)?$/.test(release) : release !== version) {
    fail(`the channel manifest for Rust ${version} describes rustc ${rustc}`);
  }
  if (beta && date !== beta[1]) {
    fail(`the channel manifest for Rust ${version} is dated ${date}`);
  }
  return date;
}

/**
 * Verify each inventoried Rust toolchain against its own release's channel manifest.
 *
 * The policy entry's `manifest` must be the one its `version` names, so that a reader of
 * the policy sees the URL that was checked; the manifest must match the reviewed digest
 * and describe that release; and its release date must have cleared the cool-off.
 * `fetchManifest` returns a manifest's bytes, and is a parameter so the tests can serve
 * manifests without the network.
 */
export async function verifyRustToolchains(rustToolchains, context, fetchManifest = fetchBuffer) {
  for (const item of rustToolchains) {
    const url = rustManifestUrl(requiredString(item?.version, "Rust toolchain version"));
    if (item.manifest !== url) {
      fail(`Rust ${item.version} names the manifest ${item.manifest}, but that release's manifest is ${url}`);
    }
    const manifest = await fetchManifest(url);
    assertEqualProvenance(
      `Rust ${item.version} channel manifest digest`,
      item.sha256,
      createHash("sha256").update(manifest).digest("hex"),
    );
    const releaseDate = rustManifestReleaseDate(item.version, manifest.toString("utf8"));
    assertAged(
      {
        ecosystem: "rust-toolchain",
        name: "rust",
        version: item.version,
        publishedAt: `${releaseDate}T00:00:00Z`,
      },
      context.now,
      context.minimumAgeDays,
      context.exceptions,
      context.firstParty,
    );
  }
}

/**
 * Require every `cargo install` to be an inventoried tool at its reviewed version.
 *
 * `cargo install <tool>` resolves the newest release, which bypasses the cool-off the
 * way an unpinned `npx` does, and nothing in a lockfile records what it chose. So every
 * `cargo install` line in `texts`, which maps each inventoried file and every workflow
 * to its contents, must name a tool inventoried for that file, with `--locked` so its
 * own lockfile decides its dependencies, and exactly the reviewed `--version`. Each
 * inventoried file must also install its tool at least once, so the pin cannot rot in a
 * file that stopped using it. A full-line `#` comment is neither: it may mention any
 * command, and a commented-out install installs nothing.
 */
export function validateCargoToolPins(cargoTools, texts) {
  const inventoried = new Map();
  for (const tool of cargoTools) {
    requiredString(tool?.name, "cargo tool name");
    requiredString(tool?.version, `cargo tool ${tool.name} version`);
    for (const file of tool.files ?? []) {
      inventoried.set(file, [...(inventoried.get(file) ?? []), tool]);
    }
  }
  for (const [file, text] of Object.entries(texts)) {
    const tools = inventoried.get(file) ?? [];
    const installed = new Set();
    for (const [line] of text.matchAll(/^.*\bcargo(?:\s+\+\S+)?\s+install\b.*$/gm)) {
      if (/^\s*#/.test(line)) {
        continue;
      }
      const tool = tools.find((candidate) =>
        new RegExp(`(?:^|\\s)${escapeRegExp(candidate.name)}(?:\\s|$)`).test(line),
      );
      if (!tool) {
        fail(`${file} runs an uninventoried cargo install: ${line.trim()}`);
      }
      const versions = [...line.matchAll(/--version(?:\s+|=)["']?([^\s"']+)/g)].map((match) => match[1]);
      if (!/(?:^|\s)--locked(?:\s|$)/.test(line) || versions.length !== 1 || versions[0] !== tool.version) {
        fail(`${file} must install ${tool.name} with --locked --version ${tool.version}: ${line.trim()}`);
      }
      installed.add(tool.name);
    }
    for (const tool of tools) {
      if (!installed.has(tool.name)) {
        fail(`${file} does not install cargo tool ${tool.name}@${tool.version}`);
      }
    }
  }
}

async function verifyCargoTools(policy, root, workflows, context) {
  const tools = policy.bootstrap.cargoTools;
  await mapLimit(tools, 4, async (item) => {
    const metadata = await fetchJson(
      `https://crates.io/api/v1/crates/${encodeURIComponent(item.name)}/${encodeURIComponent(item.version)}`,
    );
    const version = metadata.version;
    if (!version || version.num !== item.version || version.yanked) {
      fail(`cargo tool ${item.name}@${item.version} is absent or yanked`);
    }
    assertEqualProvenance(`cargo tool ${item.name}@${item.version} checksum`, item.checksum, version.checksum);
    assertAged(
      { ecosystem: "cargo", name: item.name, version: item.version, publishedAt: version.created_at },
      context.now,
      context.minimumAgeDays,
      context.exceptions,
      context.firstParty,
    );
  });
  const texts = Object.fromEntries(workflows.map((workflow) => [workflow.path, workflow.text]));
  for (const file of new Set(tools.flatMap((item) => item.files))) {
    texts[file] ??= await readFile(path.join(root, file), "utf8");
  }
  validateCargoToolPins(tools, texts);
}

function escapeRegExp(value) {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

async function verifyActions(actions, context) {
  const unique = [
    ...new Map(actions.map((item) => [`${item.repository}@${item.revision}`, item])).values(),
  ];
  await mapLimit(unique, 4, async (item) => {
    const commit = await fetchJson(
      `https://api.github.com/repos/${item.repository}/commits/${item.revision}`,
    );
    assertEqualProvenance(`GitHub action ${item.repository} commit`, item.revision, commit.sha);
    if (commit.commit?.verification?.verified !== true) {
      fail(`GitHub action ${item.repository}@${item.revision} commit is not verified`);
    }
    assertAged(
      {
        ecosystem: "github-action",
        name: item.repository,
        version: item.revision,
        publishedAt: commit.commit?.committer?.date,
      },
      context.now,
      context.minimumAgeDays,
      context.exceptions,
      context.firstParty,
    );
  });
}

async function verifyBootstrap(policy, root, context) {
  const inventoriedFiles = new Set(
    [...policy.bootstrap.npm, ...policy.bootstrap.githubReleases].flatMap((item) => item.files),
  );
  const shellFiles = await shellFilesUnder(root, [".agents", ".claude", ".codex", "scripts"]);
  validateDownloadScripts(shellFiles, inventoriedFiles);

  for (const item of policy.bootstrap.npm) {
    const metadata = await fetchJson(`https://registry.npmjs.org/${encodeURIComponent(item.name)}`);
    const version = metadata.versions?.[item.version];
    if (!version) {
      fail(`bootstrap npm package ${item.name}@${item.version} is absent`);
    }
    assertEqualProvenance(`bootstrap ${item.name}@${item.version} integrity`, item.integrity, version.dist?.integrity);
    assertEqualProvenance(`bootstrap ${item.name}@${item.version} tarball`, item.tarball, version.dist?.tarball);
    assertAged(
      { ecosystem: "npm", name: item.name, version: item.version, publishedAt: metadata.time?.[item.version] },
      context.now,
      context.minimumAgeDays,
      context.exceptions,
      context.firstParty,
    );
    const versionSourceText = item.versionSource
      ? await readFile(path.join(root, item.versionSource.file), "utf8").catch(() => null)
      : null;
    for (const file of item.files) {
      const text = await readFile(path.join(root, file), "utf8");
      validateBootstrapPin(file, text, item, versionSourceText);
    }
  }

  for (const item of policy.bootstrap.githubReleases) {
    const release = await fetchJson(
      `https://api.github.com/repos/${item.repository}/releases/tags/${encodeURIComponent(item.tag)}`,
    );
    if (release.draft || release.prerelease) {
      fail(`bootstrap release ${item.repository}@${item.tag} is not final`);
    }
    assertAged(
      {
        ecosystem: "github-release",
        name: item.repository,
        version: item.tag,
        publishedAt: release.published_at,
      },
      context.now,
      context.minimumAgeDays,
      context.exceptions,
      context.firstParty,
    );
    const fileTexts = await Promise.all(
      item.files.map(async (file) => [file, await readFile(path.join(root, file), "utf8")]),
    );
    for (const [file, text] of fileTexts) {
      const missingDirectDownload =
        item.requireAssetDigestsInFiles &&
        !text.includes(`github.com/${item.repository}/releases/download/`);
      if (!text.includes(item.version) || missingDirectDownload) {
        fail(`${file} does not pin bootstrap release ${item.repository}@${item.version}`);
      }
    }
    for (const [assetName, digest] of Object.entries(item.assets)) {
      const remote = release.assets?.find((asset) => asset.name === assetName);
      assertEqualProvenance(`bootstrap ${item.repository} ${assetName} digest`, digest, remote?.digest);
      if (item.requireAssetDigestsInFiles) {
        for (const [file, text] of fileTexts) {
          if (!text.includes(digest.replace(/^sha256:/, ""))) {
            fail(`${file} is missing the reviewed digest for ${assetName}`);
          }
        }
      }
    }
  }

  await verifyRustToolchains(policy.bootstrap.rustToolchains, context);
  const rustFiles = [...new Set(policy.bootstrap.rustToolchains.flatMap((item) => item.files))];
  validateRustToolchainPins(
    policy.bootstrap.rustToolchains,
    Object.fromEntries(
      await Promise.all(rustFiles.map(async (file) => [file, await readFile(path.join(root, file), "utf8")])),
    ),
  );

  for (const item of policy.bootstrap.nodeRuntimes) {
    const releases = await fetchJson("https://nodejs.org/dist/index.json");
    const release = releases.find((candidate) => candidate.version === `v${item.version}`);
    if (!release) {
      fail(`Node.js ${item.version} is absent from the official release index`);
    }
    assertAged(
      {
        ecosystem: "node-runtime",
        name: "node",
        version: item.version,
        publishedAt: `${release.date}T00:00:00Z`,
      },
      context.now,
      context.minimumAgeDays,
      context.exceptions,
      context.firstParty,
    );
    const shasums = await fetchBuffer(item.shasums);
    assertEqualProvenance(
      `Node.js ${item.version} SHASUMS256 digest`,
      item.sha256,
      createHash("sha256").update(shasums).digest("hex"),
    );
    for (const file of item.files) {
      const text = await readFile(path.join(root, file), "utf8");
      if (!text.includes(`node-version: ${item.version}`)) {
        fail(`${file} does not pin Node.js ${item.version}`);
      }
    }
  }

  for (const group of policy.bootstrap.identicalFileGroups) {
    const contents = await Promise.all(group.map((file) => readFile(path.join(root, file), "utf8")));
    if (!contents.every((content) => content === contents[0])) {
      fail(`bootstrap copies have diverged: ${group.join(", ")}`);
    }
  }
}

export function validatePolicy(policy) {
  if (policy.schema !== 1 || !Number.isInteger(policy.minimumAgeDays) || policy.minimumAgeDays < 14) {
    fail("supply-chain policy must use schema 1 and a minimum age of at least 14 days");
  }
  validateExceptions(policy.exceptions);
  validateFirstParty(policy.firstParty ?? []);
  if (
    !Array.isArray(policy.bootstrap?.npm) ||
    !Array.isArray(policy.bootstrap?.githubReleases) ||
    !Array.isArray(policy.bootstrap?.rustToolchains) ||
    !Array.isArray(policy.bootstrap?.nodeRuntimes) ||
    !Array.isArray(policy.bootstrap?.cargoTools) ||
    !Array.isArray(policy.bootstrap?.identicalFileGroups)
  ) {
    fail("supply-chain policy is missing bootstrap inventories");
  }
}

async function main() {
  const policy = JSON.parse(await readFile(path.join(ROOT, "supply-chain-policy.json"), "utf8"));
  validatePolicy(policy);
  const context = {
    now: new Date(),
    minimumAgeDays: policy.minimumAgeDays,
    exceptions: policy.exceptions,
    firstParty: policy.firstParty ?? [],
  };
  const [cargoTexts, npmText, frontendReferenceTexts, packageText, uvTexts, workflows] = await Promise.all([
    Promise.all(CARGO_LOCKS.map((lock) => readFile(path.join(ROOT, ...lock), "utf8"))),
    readFile(path.join(ROOT, "package-lock.json"), "utf8"),
    Promise.all(FRONTEND_REFERENCE_LOCKS.map((lock) => readFile(path.join(ROOT, ...lock), "utf8"))),
    readFile(path.join(ROOT, "package.json"), "utf8"),
    Promise.all(UV_LOCKS.map((lock) => readFile(path.join(ROOT, ...lock), "utf8"))),
    workflowFiles(ROOT),
  ]);
  const cargo = [...new Map(
    cargoTexts.flatMap(parseCargoLock).map((item) => [
      `${item.name}@${item.version}:${item.checksum}`, item,
    ]),
  ).values()];
  const npm = [
    ...parseNpmLock(npmText),
    ...frontendReferenceTexts.flatMap((text) => parseNpmLock(text, { allowVendored: false })),
  ];
  // A vendored first-party package is built from its own lockfile, so CI installs that
  // tree too: verify it as strictly as this one. A missing lockfile means the submodule
  // was not checked out, which would otherwise pass as an empty tree.
  const gitmodulesText = await readFile(path.join(ROOT, ".gitmodules"), "utf8").catch((error) => {
    if (error.code === "ENOENT") return "";
    throw error;
  });
  for (const directory of validateVendoredNpm(parseNpmVendored(npmText), context.firstParty, gitmodulesText)) {
    verifyVendoredGitlink(ROOT, directory);
    const lockPath = path.join(ROOT, directory, "package-lock.json");
    const vendoredText = await readFile(lockPath, "utf8").catch((error) => {
      throw new Error(`${directory}/package-lock.json is missing; check out submodules first`, { cause: error });
    });
    npm.push(...parseNpmLock(vendoredText, { allowVendored: false }));
  }
  const python = uvTexts.flatMap((text) => parseUvLock(text));
  const actions = parseActionUses(workflows);
  validateWorkflowSecurity(workflows);
  validateSupplyChainTestLists(packageText, workflows);

  await Promise.all([
    verifyCargo(cargo, context),
    verifyNpm(npm, context),
    verifyPython(python, context),
    verifyActions(actions, context),
    verifyBootstrap(policy, ROOT, context),
    verifyCargoTools(policy, ROOT, workflows, context),
  ]);
  console.log(
    `supply-chain: verified ${cargo.length} Cargo packages, ${npm.length} npm packages, ` +
      `${python.length} Python packages, ${actions.length} action uses, and all bootstrap pins`,
  );
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  main().catch((error) => {
    console.error(`supply-chain: ${error.message}`);
    process.exitCode = 1;
  });
}
