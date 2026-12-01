#!/usr/bin/env node

// Refuse a build environment whose Rust flags drop this checkout's `-D warnings`.
//
// .cargo/config.toml denies warnings for every build in this checkout, but cargo takes its
// flags from one source: RUSTFLAGS, CARGO_ENCODED_RUSTFLAGS, or a
// CARGO_TARGET_<triple>_RUSTFLAGS in the environment replaces that setting. An empty
// RUSTFLAGS or CARGO_ENCODED_RUSTFLAGS replaces it too; an empty per-target variable does
// not, and leaves the file's flags in place. (CARGO_BUILD_RUSTFLAGS is the file's own
// setting, and adds to it.)
// `make clippy` passes `-D warnings` itself; the test targets rely on the file, so under,
// say, RUSTFLAGS="-C target-cpu=native" they would pass a warning that CI, whose RUSTFLAGS
// carries `-D warnings`, refuses, and `make check` would stop predicting CI. The
// Makefile's `warnings-policy` preflight runs this once, before the first test target
// compiles, and passes the goal to name in its remedy.
//
// A variable that carries `-D warnings` and then contradicts it (`-A warnings`,
// `--cap-lints warn`) passes: that is a deliberate choice, not an ordinary environment.

import { pathToFileURL } from "node:url";

const REPLACING = /^(?:RUSTFLAGS|CARGO_ENCODED_RUSTFLAGS|CARGO_TARGET_[A-Z0-9_]+_RUSTFLAGS)$/;
const PER_TARGET = /^CARGO_TARGET_[A-Z0-9_]+_RUSTFLAGS$/;

// Unicode White_Space, the property Rust's `str::trim` and `split_whitespace` use.
// JavaScript's `trim` and `\s` differ from it (U+FEFF is whitespace to them, U+0085 is
// not), so they would accept flags cargo reads differently.
const WHITE_SPACE = /\p{White_Space}+/u;
const EDGE_WHITE_SPACE = /^\p{White_Space}+|\p{White_Space}+$/gu;

/**
 * Split one flags variable into the arguments rustc receives, as cargo 1.100 does:
 * CARGO_ENCODED_RUSTFLAGS on the ASCII unit separator, so an argument may hold a space;
 * RUSTFLAGS on the ASCII space, each piece trimmed of whitespace, so `-D<tab>warnings` is
 * one argument that denies nothing; and a per-target variable, a configuration list, on
 * any whitespace (reviews C4 and D1 on #236).
 */
export function rustflagArguments(name, value) {
  if (name === "CARGO_ENCODED_RUSTFLAGS") return value.split("\x1f");
  const pieces =
    name === "RUSTFLAGS"
      ? value.split(" ").map((piece) => piece.replace(EDGE_WHITE_SPACE, ""))
      : value.split(WHITE_SPACE);
  return pieces.filter((argument) => argument !== "");
}

/** A value as one readable line: control characters and the encoded separator escaped. */
function shown(value) {
  return JSON.stringify(value).slice(1, -1);
}

/** Whether rustc arguments make warnings errors, in any of the spellings rustc accepts. */
export function deniesWarnings(args) {
  return args.some(
    (argument, index) =>
      argument === "-Dwarnings" ||
      argument === "--deny=warnings" ||
      ((argument === "-D" || argument === "--deny") && args[index + 1] === "warnings"),
  );
}

/**
 * Return one message for each variable in `environment` that replaces the checkout's
 * `-D warnings` without carrying it, sorted by name. An empty list means the
 * environment keeps the policy.
 */
export function warningsPolicyViolations(environment) {
  return Object.entries(environment)
    .filter(([name, value]) => REPLACING.test(name) && typeof value === "string")
    // An empty per-target variable leaves the file's flags in place (review D2 on #236).
    .filter(([name, value]) => !(PER_TARGET.test(name) && rustflagArguments(name, value).length === 0))
    .filter(([name, value]) => !deniesWarnings(rustflagArguments(name, value)))
    .sort(([left], [right]) => (left < right ? -1 : left > right ? 1 : 0))
    .map(
      ([name, value]) =>
        `${name}="${shown(value)}" replaces the -D warnings in .cargo/config.toml.`,
    );
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const goal = process.argv[2] || "check";
  const violations = warningsPolicyViolations(process.env);
  for (const violation of violations) {
    console.error(`error: ${violation}`);
  }
  if (violations.length > 0) {
    console.error("       Builds here would then pass a warning CI refuses. Add -D warnings to it, or");
    console.error(`       unset it, and run make ${goal} again.`);
    process.exitCode = 1;
  }
}
