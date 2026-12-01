import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

// The Makefile's `target-owner` guard against the pinned cargo itself, where
// scripts/cargo-target.test.mjs plants a layout by hand. A planted layout is only what
// cargo did when the test was written: moving the pin to 1.100 moved cargo's
// fingerprints, and the guard went on passing that test while it removed nothing
// (fdu-u8r9). This test builds a crate, so it runs where the pinned toolchain is
// installed (`make check`, and CI's test job), not in the supply-chain job, which
// installs no Rust.

const ROOT = dirname(dirname(fileURLToPath(import.meta.url)));

test("cargo rebuilds a workspace crate once the guard runs for another checkout (fdu-u8r9)", () => {
  // Run from this checkout, where rust-toolchain.toml selects the pin, and build a crate
  // named like a workspace package.
  const scratch = mkdtempSync(join(tmpdir(), "fdu-target-owner-cargo-"));
  const crate = join(scratch, "fdu-probe");
  const target = join(scratch, "target");
  mkdirSync(join(crate, "src"), { recursive: true });
  writeFileSync(
    join(crate, "Cargo.toml"),
    '[package]\nname = "fdu-probe"\nversion = "0.0.0"\nedition = "2024"\n\n[workspace]\n',
  );
  writeFileSync(join(crate, "src", "lib.rs"), "pub fn probe() {}\n");
  // Cargo's JSON messages say whether it compiled the probe, whatever CARGO_TERM_COLOR
  // (CI's is `always`) does to the status lines.
  const compiles = () => {
    const result = spawnSync(
      "cargo",
      [
        "build",
        "--offline",
        "--message-format=json",
        "--manifest-path",
        join(crate, "Cargo.toml"),
      ],
      { cwd: ROOT, encoding: "utf8", env: { ...process.env, CARGO_TARGET_DIR: target } },
    );
    assert.equal(result.status, 0, result.stderr);
    const artifact = result.stdout
      .split("\n")
      .filter((line) => line.startsWith("{"))
      .map((line) => JSON.parse(line))
      .find(
        (message) => message.reason === "compiler-artifact" && message.target?.name === "fdu_probe",
      );
    assert(artifact, `cargo reported no artifact for the probe:\n${result.stdout}`);
    return !artifact.fresh;
  };
  try {
    assert(compiles(), "the first build compiles the probe");
    assert(!compiles(), "an unchanged probe is fresh, so a rebuild below is the guard's doing");
    writeFileSync(join(target, ".fdu-checkout"), "/elsewhere/other-worktree\n");
    const guard = spawnSync(
      "make",
      ["--no-print-directory", "target-owner", `CARGO_TARGET=${target}`],
      { cwd: ROOT, encoding: "utf8" },
    );
    assert.equal(guard.status, 0, guard.stderr);
    assert.match(guard.stdout, /last built from \/elsewhere\/other-worktree/);
    assert(compiles(), "the guard left another checkout's build of a workspace crate fresh");
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
});
