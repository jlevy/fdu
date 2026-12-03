import assert from "node:assert/strict";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { spawnSync } from "node:child_process";
import test from "node:test";
import { fileURLToPath } from "node:url";

import { cargoTargetDir, debugFdu } from "./cargo-target.mjs";

const ROOT = dirname(dirname(fileURLToPath(import.meta.url)));
// A directory that is not `<checkout>/target`, the way AGENTS.md asks worktrees to build.
const ELSEWHERE = join(tmpdir(), "fdu-elsewhere-target");

function dryRun(target, env = {}, variables = []) {
  const result = spawnSync("make", ["--no-print-directory", "-n", target, ...variables], {
    cwd: ROOT,
    encoding: "utf8",
    env: { ...process.env, ...env },
  });
  assert.equal(result.status, 0, `${target}: ${result.stderr}`);
  return result.stdout;
}

test("the scripts find the build where CARGO_TARGET_DIR put it", () => {
  const env = { ...process.env, CARGO_TARGET_DIR: ELSEWHERE };
  assert.equal(cargoTargetDir(ROOT, env), ELSEWHERE);
  const exe = process.platform === "win32" ? ".exe" : "";
  assert.equal(debugFdu(ROOT, env), join(ELSEWHERE, "debug", `fdu${exe}`));
});

test("every gate that runs a built binary runs the one cargo built (fdu-bi9a, fdu-dfbu)", () => {
  const env = { CARGO_TARGET_DIR: ELSEWHERE };
  const consumers = {
    "path-independence": `FDU_BIN="${ELSEWHERE}/debug/fdu"`,
    "test-terminal": `FDU_BIN="\${FDU_BIN:-${ELSEWHERE}/debug/fdu}"`,
    demo: `PATH="${ELSEWHERE}/release:$PATH"`,
    "test-performance": `CARGO_TARGET_DIR="${ELSEWHERE}"`,
    "release-rehearse": `"${ELSEWHERE}/package/fdu-core-$version.crate"`,
  };
  for (const [target, expected] of Object.entries(consumers)) {
    const recipe = dryRun(target, env);
    assert(recipe.includes(expected), `${target} does not use ${ELSEWHERE}:\n${recipe}`);
    assert(!recipe.includes(join(ROOT, "target")), `${target} still names ${ROOT}/target`);
  }
});

test("a cargo that cannot answer still leaves CARGO_TARGET_DIR in charge", () => {
  // The same fallback order as scripts/cargo-target.mjs, so Make and the scripts cannot
  // disagree about which binary a gate runs.
  const moved = dryRun("path-independence", { CARGO_TARGET_DIR: ELSEWHERE }, ["CARGO=false"]);
  assert(moved.includes(`FDU_BIN="${ELSEWHERE}/debug/fdu"`), moved);
  // The guard falls back to the target directory, where such a cargo keeps its units.
  const guarded = dryRun("target-owner", { CARGO_TARGET_DIR: ELSEWHERE }, ["CARGO=false"]);
  assert(guarded.includes(`units="${ELSEWHERE}"`), guarded);
  const env = { ...process.env };
  delete env.CARGO_TARGET_DIR;
  const result = spawnSync(
    "make",
    ["--no-print-directory", "-n", "path-independence", "CARGO=false"],
    { cwd: ROOT, encoding: "utf8", env },
  );
  assert.equal(result.status, 0, result.stderr);
  assert(result.stdout.includes(`FDU_BIN="${join(ROOT, "target")}/debug/fdu"`), result.stdout);
});

test("no gate names a literal target/ build path", () => {
  // `$(CARGO_TARGET)/debug` is the answer; `target/debug` is the assumption it replaced.
  const literal = /(?<![\w)$}./-])(?:\.\.?\/)*target\/(?:debug|release|profiling|package)\b/;
  const joined = /join\(\s*root\s*,\s*['"]target['"]/;
  const sources = [
    "Makefile",
    ...readdirSync(join(ROOT, "scripts", "demo"))
      .filter((name) => name.endsWith(".yaml"))
      .map((name) => join("scripts", "demo", name)),
    ...readdirSync(join(ROOT, "scripts"))
      // cargo-target.mjs holds the one fallback, for a cargo that cannot answer.
      .filter((name) => name.endsWith(".mjs") && !name.endsWith(".test.mjs"))
      .filter((name) => name !== "cargo-target.mjs")
      .map((name) => join("scripts", name)),
  ];
  for (const source of sources) {
    readFileSync(join(ROOT, source), "utf8")
      .split("\n")
      .forEach((line, index) => {
        if (/^\s*(#|\/\/|\*)/.test(line)) return;
        assert(!literal.test(line) && !joined.test(line), `${source}:${index + 1}: ${line.trim()}`);
      });
  }
});

// The guard acts where cargo keeps build units (CARGO_UNITS), so a planted layout is
// handed over there; naming only CARGO_TARGET would leave the guard on this checkout's.
function ownerRun(target) {
  return spawnSync("make", ["--no-print-directory", "target-owner", `CARGO_UNITS=${target}`], {
    cwd: ROOT,
    encoding: "utf8",
  });
}

test("a target directory another checkout built is rebuilt from this one (fdu-8whh)", () => {
  const scratch = mkdtempSync(join(tmpdir(), "fdu-target-owner-"));
  const target = join(scratch, "target");
  const stamp = join(target, ".fdu-checkout");
  // Cargo's layout: each package's units under `<profile>/build/<package>/<hash>/`, a
  // cross target's under `<triple>/<profile>/build/`. scripts/target-owner.test.mjs asks
  // the pinned cargo itself.
  const workspace = [
    join(target, "debug", "build", "fdu-core", "0123456789abcdef"),
    join(target, "debug", "build", "fdu", "fedcba9876543210"),
    join(target, "release", "build", "fdu-py", "0123456789abcdef"),
    join(target, "x86_64-pc-windows-msvc", "debug", "build", "fdu-core", "0123456789abcdef"),
  ];
  const dependency = join(target, "debug", "build", "serde", "0123456789abcdef");
  const plant = () => {
    for (const directory of [...workspace, dependency]) {
      mkdirSync(join(directory, "fingerprint"), { recursive: true });
      writeFileSync(join(directory, "fingerprint", "lib-x"), "fingerprint");
    }
  };
  try {
    // Built before the check existed: nobody is recorded, so nothing can be trusted.
    plant();
    let result = ownerRun(target);
    assert.equal(result.status, 0, result.stderr);
    assert.match(result.stdout, /an unrecorded checkout/);
    for (const directory of workspace) assert(!existsSync(directory), directory);
    assert(existsSync(dependency), "a dependency's fingerprint is kept");
    assert.equal(readFileSync(stamp, "utf8").trim(), ROOT);

    // This checkout's own build is left alone.
    plant();
    result = ownerRun(target);
    assert.equal(result.status, 0, result.stderr);
    assert.equal(result.stdout, "");
    for (const directory of workspace) assert(existsSync(directory), directory);

    // Another checkout built here since: its outputs are not this checkout's.
    writeFileSync(stamp, "/elsewhere/other-worktree\n");
    result = ownerRun(target);
    assert.equal(result.status, 0, result.stderr);
    assert.match(result.stdout, /last built from \/elsewhere\/other-worktree/);
    for (const directory of workspace) assert(!existsSync(directory), directory);
    assert(existsSync(dependency));
    assert.equal(readFileSync(stamp, "utf8").trim(), ROOT);

    // A directory that does not exist yet is simply claimed.
    const fresh = join(scratch, "fresh");
    result = ownerRun(fresh);
    assert.equal(result.status, 0, result.stderr);
    assert.equal(result.stdout, "");
    assert.equal(readFileSync(join(fresh, ".fdu-checkout"), "utf8").trim(), ROOT);
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
});

test("every target that compiles a workspace crate first checks who owns the target directory", () => {
  const makefile = readFileSync(join(ROOT, "Makefile"), "utf8");
  const compiles =
    /\$\(CARGO\)(?:\s+\+\S+)?\s+(?:build|test|clippy|doc|check|package|run)\b|maturin build|\s--group dev\b.*\bpytest\b|run_concurrency\.py/;
  const builders = new Set();
  let currentTargets = [];
  for (const line of makefile.split("\n")) {
    if (!line.startsWith("\t")) {
      const match = line.match(/^([A-Za-z0-9_.-]+(?:\s+[A-Za-z0-9_.-]+)*):(?!=)/);
      if (match) currentTargets = match[1].split(/\s+/);
      else if (line.trim() !== "" && !line.startsWith("#")) currentTargets = [];
      continue;
    }
    if (compiles.test(line)) for (const target of currentTargets) builders.add(target);
  }
  assert(builders.has("build") && builders.has("python-check"), [...builders].join(" "));
  const database = spawnSync("make", ["-qp"], { cwd: ROOT, encoding: "utf8" }).stdout;
  for (const target of builders) {
    const rule = database.split("\n").find((line) => line.startsWith(`${target}:`));
    assert.match(rule ?? "", /(?:^|\s)target-owner(?:\s|$)/, `${target}: ${rule}`);
  }
});

test("the sdist smoke builds the sdist in target and build directories of its own", () => {
  // Named, not unset: an unset CARGO_TARGET_DIR leaves CARGO_BUILD_TARGET_DIR and
  // build.target-dir in charge, and an unset CARGO_BUILD_BUILD_DIR leaves build.build-dir.
  // Both are set for the install command itself, inside the directory the trap removes.
  const recipe = dryRun("python-sdist-smoke", { CARGO_TARGET_DIR: ELSEWHERE });
  assert.match(recipe, /trap 'rm -r -- "\$sdist_dir"' EXIT/, recipe);
  const install = recipe
    .replace(/\\\n\s*/g, " ")
    .split("&&")
    .find((command) => /\bpip install\b/.test(command));
  for (const variable of ["CARGO_TARGET_DIR", "CARGO_BUILD_BUILD_DIR"]) {
    // An assignment before the command, among others, and nothing else.
    const named = new RegExp(`^\\s*(?:\\S+=\\S+\\s+)*${variable}="\\$sdist_dir/`);
    assert.match(install ?? "", named, recipe);
  }
});

test("python-check rebuilds the editable native extension before pytest (fdu-35b1, fdu-ukg6)", () => {
  // uv reinstalls a local project only when its cache keys change, and by default those
  // are Python metadata files, so a Rust change left the old _native.abi3.so in place and
  // pytest ran the current wrappers against it. Keys cannot fix it here: uv reads them
  // only from pyproject.toml and warns that the adjacent uv.toml overrides them.
  const recipe = dryRun("python-check");
  const pytest = recipe.split("\n").filter((line) => /\bpytest\b/.test(line));
  assert.equal(pytest.length, 1, recipe);
  assert.match(pytest[0], /\s--reinstall-package fdu\s/, pytest[0]);
});
