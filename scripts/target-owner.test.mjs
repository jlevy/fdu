import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

// The Makefile's `target-owner` guard against the pinned cargo itself, where
// scripts/cargo-target.test.mjs plants a layout by hand. A planted layout is only what
// cargo did when the test was written: moving the pin to 1.100 moved cargo's
// fingerprints, and the guard went on passing that test while it removed nothing
// (fdu-u8r9). These tests run cargo, so they run where the pinned toolchain is installed
// (`make check`, and CI's test job), not in the supply-chain job, which installs no Rust.

const ROOT = dirname(dirname(fileURLToPath(import.meta.url)));

// The tests choose the build directory themselves, so one set in the caller's environment
// cannot stand in for the default.
function environment(env) {
  const base = { ...process.env };
  delete base.CARGO_BUILD_BUILD_DIR;
  return { ...base, ...env };
}

// Every cargo call runs from this checkout, where rust-toolchain.toml selects the pin.
function cargo(args, env = {}) {
  const result = spawnSync("cargo", args, {
    cwd: ROOT,
    encoding: "utf8",
    env: environment(env),
    maxBuffer: 64 * 1024 * 1024,
  });
  assert.equal(result.status, 0, `cargo ${args.join(" ")}:\n${result.stderr}`);
  return result.stdout;
}

function metadata(env, manifest) {
  const where = manifest ? ["--manifest-path", manifest] : [];
  return JSON.parse(cargo(["metadata", "--format-version", "1", "--no-deps", ...where], env));
}

function guard(variables = [], env = {}) {
  return spawnSync("make", ["--no-print-directory", "target-owner", ...variables], {
    cwd: ROOT,
    encoding: "utf8",
    env: environment(env),
  });
}

// Cargo keeps build units in its build directory (`build.build-dir`), which defaults to the
// target directory but need not be it. A build directory shared by several checkouts is
// the hazard the guard exists for; a per-checkout template keeps them apart, and the guard
// must not fail there either.
const BUILD_DIRECTORIES = {
  "the default build directory": () => ({}),
  "a build directory apart from the target directory": (scratch) => ({
    CARGO_BUILD_BUILD_DIR: join(scratch, "build"),
  }),
  "a per-checkout build-directory template": (scratch) => ({
    CARGO_BUILD_BUILD_DIR: join(scratch, "builds", "{workspace-path-hash}"),
  }),
};

test("the guard looks where cargo keeps this workspace's build units", () => {
  const scratch = mkdtempSync(join(tmpdir(), "fdu-target-owner-units-"));
  try {
    for (const [name, configure] of Object.entries(BUILD_DIRECTORIES)) {
      const env = { CARGO_TARGET_DIR: join(scratch, "target"), ...configure(scratch) };
      const { target_directory: target, build_directory: units } = metadata(env);
      // Set apart, or the configuration is not the one named.
      if (env.CARGO_BUILD_BUILD_DIR) assert.notEqual(units, target, name);
      const result = guard(["-n"], env);
      assert.equal(result.status, 0, `${name}: ${result.stderr}`);
      assert(result.stdout.includes(`units="${units}"`), `${name}:\n${result.stdout}`);
    }
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
});

// The pinned rustc's host triple: `--target` with it writes the cross-target layout and
// needs no other rustup target installed.
function hostTriple() {
  const result = spawnSync("rustc", ["-vV"], { cwd: ROOT, encoding: "utf8" });
  assert.equal(result.status, 0, result.stderr);
  return /^host: (\S+)$/m.exec(result.stdout)[1];
}

for (const [name, configure] of Object.entries(BUILD_DIRECTORIES)) {
  test(`cargo rebuilds a workspace crate once the guard runs for another checkout, with ${name} (fdu-u8r9)`, () => {
    // A crate named like a workspace package, with a path dependency that is not, built
    // for the host both without and with `--target`: cargo keeps the units under
    // `<profile>/build/` and `<triple>/<profile>/build/` respectively.
    const scratch = mkdtempSync(join(tmpdir(), "fdu-target-owner-cargo-"));
    const crate = join(scratch, "fdu-probe");
    const dependency = join(scratch, "probe-dep");
    mkdirSync(join(crate, "src"), { recursive: true });
    mkdirSync(join(dependency, "src"), { recursive: true });
    writeFileSync(
      join(crate, "Cargo.toml"),
      '[package]\nname = "fdu-probe"\nversion = "0.0.0"\nedition = "2024"\n\n' +
        '[dependencies]\nprobe-dep = { path = "../probe-dep" }\n\n[workspace]\n',
    );
    writeFileSync(join(crate, "src", "lib.rs"), "pub fn probe() {\n    probe_dep::dep();\n}\n");
    writeFileSync(
      join(dependency, "Cargo.toml"),
      '[package]\nname = "probe-dep"\nversion = "0.0.0"\nedition = "2024"\n',
    );
    writeFileSync(join(dependency, "src", "lib.rs"), "pub fn dep() {}\n");
    const manifest = join(crate, "Cargo.toml");
    const env = { CARGO_TARGET_DIR: join(scratch, "target"), ...configure(scratch) };
    const host = hostTriple();
    const layouts = { "<profile>/build": [], "<triple>/<profile>/build": ["--target", host] };
    // Cargo's JSON messages say what it compiled, whatever CARGO_TERM_COLOR (CI's is
    // `always`) does to the status lines.
    const compiled = (layout) => {
      const messages = cargo(
        [
          "build",
          "--offline",
          "--message-format=json",
          "--manifest-path",
          manifest,
          ...layouts[layout],
        ],
        env,
      )
        .split("\n")
        .filter((line) => line.startsWith("{"))
        .map((line) => JSON.parse(line))
        .filter((message) => message.reason === "compiler-artifact");
      const fresh = {};
      for (const message of messages) fresh[message.target.name] = message.fresh;
      assert.deepEqual(Object.keys(fresh).sort(), ["fdu_probe", "probe_dep"], layout);
      return { probe: !fresh.fdu_probe, dependency: !fresh.probe_dep };
    };
    try {
      for (const layout of Object.keys(layouts)) {
        assert.deepEqual(compiled(layout), { probe: true, dependency: true }, layout);
      }
      for (const layout of Object.keys(layouts)) {
        // Fresh now, so a rebuild below is the guard's doing.
        assert.deepEqual(compiled(layout), { probe: false, dependency: false }, layout);
      }
      // The probe is its own workspace, so the guard is handed the probe's build
      // directory: under a template it is not this checkout's.
      const { build_directory: units } = metadata(env, manifest);
      writeFileSync(join(units, ".fdu-checkout"), "/elsewhere/other-worktree\n");
      const result = guard([`CARGO_UNITS=${units}`], env);
      assert.equal(result.status, 0, result.stderr);
      assert.match(result.stdout, /last built from \/elsewhere\/other-worktree/);
      assert.equal(readFileSync(join(units, ".fdu-checkout"), "utf8").trim(), ROOT);
      for (const layout of Object.keys(layouts)) {
        const after = compiled(layout);
        assert(
          after.probe,
          `${layout}: the guard left another checkout's build of a workspace crate fresh`,
        );
        assert(!after.dependency, `${layout}: the guard removed a dependency's build units`);
      }
    } finally {
      rmSync(scratch, { recursive: true, force: true });
    }
  });
}

test("every workspace package is named fdu or fdu-*, and no dependency is", () => {
  // The guard finds the workspace crates' units by these names alone. A member named
  // otherwise would keep another checkout's units, and a dependency named this way would
  // lose its own.
  const named = /^fdu(?:-|$)/;
  const members = metadata({}).packages.map((member) => member.name);
  for (const member of members) assert.match(member, named, "a workspace member");
  // Cargo.lock names every package, members included, so the matching names are exactly
  // the members only if no dependency matches.
  const lock = readFileSync(join(ROOT, "Cargo.lock"), "utf8");
  const locked = [...lock.matchAll(/^name = "([^"]+)"$/gm)]
    .map((match) => match[1])
    .filter((name) => named.test(name));
  assert.deepEqual(locked.sort(), [...members].sort());
});
