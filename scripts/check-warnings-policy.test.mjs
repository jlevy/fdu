import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { dirname } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

import { warningsPolicyViolations } from "./check-warnings-policy.mjs";

const ROOT = dirname(dirname(fileURLToPath(import.meta.url)));
const TARGET_RUSTFLAGS = "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS";

// Each environment keeps the checkout's -D warnings: none of these variables, one that
// carries it in a spelling rustc accepts, or CARGO_BUILD_RUSTFLAGS, which adds to the file.
const KEEPS = {
  "nothing set": {},
  "-D warnings": { RUSTFLAGS: "-D warnings" },
  "-Dwarnings among other flags": { RUSTFLAGS: "-Dwarnings -C opt-level=1" },
  "--deny warnings": { RUSTFLAGS: "-C debuginfo=0  --deny   warnings" },
  "--deny=warnings": { RUSTFLAGS: "--deny=warnings" },
  "an encoded -D warnings": { CARGO_ENCODED_RUSTFLAGS: "-D\x1fwarnings" },
  "a per-target -Dwarnings": { [TARGET_RUSTFLAGS]: "-Dwarnings" },
  "CARGO_BUILD_RUSTFLAGS without it": { CARGO_BUILD_RUSTFLAGS: "-C debuginfo=0" },
  "an unrelated flags variable": { RUSTDOCFLAGS: "" },
  // Cargo trims each RUSTFLAGS piece and splits a per-target variable on any whitespace
  // (review D1 on #236), and an empty per-target variable replaces nothing (D2).
  "a RUSTFLAGS read from a CRLF file": { RUSTFLAGS: "-D warnings\r" },
  "a tab after the space in RUSTFLAGS": { RUSTFLAGS: "-D \twarnings" },
  "a per-target -D and warnings separated by a tab": { [TARGET_RUSTFLAGS]: "-D\twarnings" },
  "an empty per-target variable": { [TARGET_RUSTFLAGS]: "" },
};

// Each environment replaces the file's flags with a set that does not deny warnings.
const DROPS = {
  "an empty RUSTFLAGS": [{ RUSTFLAGS: "" }, ["RUSTFLAGS"]],
  "other flags only": [{ RUSTFLAGS: "-C target-cpu=native" }, ["RUSTFLAGS"]],
  "another lint denied": [{ RUSTFLAGS: "-D unused" }, ["RUSTFLAGS"]],
  "a -D with nothing after it": [{ RUSTFLAGS: "-C opt-level=1 -D" }, ["RUSTFLAGS"]],
  "warnings before its -D": [{ RUSTFLAGS: "warnings -D" }, ["RUSTFLAGS"]],
  "an empty CARGO_ENCODED_RUSTFLAGS": [{ CARGO_ENCODED_RUSTFLAGS: "" }, ["CARGO_ENCODED_RUSTFLAGS"]],
  // Encoded, a space does not separate arguments, so rustc reads one argument.
  "an encoded argument holding a space": [
    { CARGO_ENCODED_RUSTFLAGS: "-D warnings" },
    ["CARGO_ENCODED_RUSTFLAGS"],
  ],
  // Cargo splits RUSTFLAGS on the ASCII space alone, so a tab or newline joins its
  // neighbours into one argument that denies nothing (review C4 on #236).
  "-D and warnings separated by a tab": [{ RUSTFLAGS: "-D\twarnings" }, ["RUSTFLAGS"]],
  "-D and warnings separated by a newline": [{ RUSTFLAGS: "-D\nwarnings" }, ["RUSTFLAGS"]],
  // A no-break space is not one cargo splits RUSTFLAGS on, and a byte-order mark is not
  // White_Space, so String.prototype.trim would wrongly accept it.
  "-D and warnings separated by a no-break space": [{ RUSTFLAGS: "-D\u00a0warnings" }, ["RUSTFLAGS"]],
  "a byte-order mark after warnings": [{ RUSTFLAGS: "-D warnings\ufeff" }, ["RUSTFLAGS"]],
  "a per-target variable without it": [{ [TARGET_RUSTFLAGS]: "-C debuginfo=0" }, [TARGET_RUSTFLAGS]],
  "one good variable beside two bad": [
    { RUSTFLAGS: "-D warnings", CARGO_ENCODED_RUSTFLAGS: "", [TARGET_RUSTFLAGS]: "-C debuginfo=0" },
    ["CARGO_ENCODED_RUSTFLAGS", TARGET_RUSTFLAGS],
  ],
};

test("an environment that keeps -D warnings passes", () => {
  for (const [label, environment] of Object.entries(KEEPS)) {
    assert.deepEqual(warningsPolicyViolations(environment), [], label);
  }
});

test("each variable that replaces -D warnings without carrying it is named", () => {
  for (const [label, [environment, names]] of Object.entries(DROPS)) {
    const violations = warningsPolicyViolations(environment);
    assert.deepEqual(
      violations.map((violation) => violation.split("=")[0]),
      names,
      label,
    );
    for (const violation of violations) {
      assert.match(violation, /replaces the -D warnings in \.cargo\/config\.toml/, label);
    }
  }
});

// The preflight as `make` runs it, in an environment holding exactly `variables` among
// the flags variables and none of a parent make's settings.
function runPreflight(variables, makeArguments = []) {
  const environment = { ...process.env };
  for (const name of Object.keys(environment)) {
    if (/RUSTFLAGS$|^MAKE(?:FLAGS|LEVEL|OVERRIDES)$|^MFLAGS$/.test(name)) {
      delete environment[name];
    }
  }
  return spawnSync("make", ["--no-print-directory", ...makeArguments, "warnings-policy"], {
    cwd: ROOT,
    encoding: "utf8",
    env: { ...environment, ...variables },
  });
}

test("the Makefile preflight passes and refuses as the policy does", () => {
  for (const variables of [{}, { RUSTFLAGS: "-D warnings" }, { CARGO_ENCODED_RUSTFLAGS: "-D\x1fwarnings" }]) {
    const result = runPreflight(variables);
    assert.equal(result.status, 0, `${JSON.stringify(variables)}: ${result.stdout}${result.stderr}`);
  }
  const refused = runPreflight({ RUSTFLAGS: "-C target-cpu=native" });
  assert.notEqual(refused.status, 0);
  assert.match(refused.stderr, /RUSTFLAGS="-C target-cpu=native" replaces the -D warnings/);
  assert.match(refused.stderr, /run make warnings-policy again/);
  // make exports a variable set on its command line to every recipe, cargo included.
  const commandLine = runPreflight({}, ["RUSTFLAGS=-C debuginfo=0"]);
  assert.notEqual(commandLine.status, 0);
  assert.match(commandLine.stderr, /RUSTFLAGS="-C debuginfo=0"/);
});

test("the targets that rely on the Cargo configuration run the preflight first", () => {
  // `make clippy` passes -D warnings itself; these compile under the file's flags alone.
  const database = spawnSync("make", ["-qp"], { cwd: ROOT, encoding: "utf8" }).stdout;
  for (const target of ["rust-test", "lib-only"]) {
    const rule = database.split("\n").find((line) => line.startsWith(`${target}:`));
    assert.match(rule ?? "", /(?:^|\s)warnings-policy(?:\s|$)/, `${target}: ${rule}`);
  }
});
