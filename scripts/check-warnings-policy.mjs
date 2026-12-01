#!/usr/bin/env node

// Refuse a build environment whose Rust flags drop this checkout's `-D warnings`.
//
// .cargo/config.toml denies warnings for every build in this checkout, but cargo takes its
// flags from one source: RUSTFLAGS, CARGO_ENCODED_RUSTFLAGS, or a
// CARGO_TARGET_<triple>_RUSTFLAGS in the environment replaces that setting, even when it
// is empty. (CARGO_BUILD_RUSTFLAGS is the file's own setting, and adds to it.)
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

/**
 * Split one flags variable into the arguments rustc receives: CARGO_ENCODED_RUSTFLAGS on
 * the ASCII unit separator, so an argument may hold a space, and the others on the ASCII
 * space alone, as cargo splits them. A tab or newline stays inside its argument, so
 * `-D<tab>warnings` is one argument that denies nothing (review C4 on #236).
 */
export function rustflagArguments(name, value) {
  return name === "CARGO_ENCODED_RUSTFLAGS"
    ? value.split("\x1f")
    : value.split(" ").filter((argument) => argument !== "");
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
    .filter(([name, value]) => !deniesWarnings(rustflagArguments(name, value)))
    .sort(([left], [right]) => (left < right ? -1 : left > right ? 1 : 0))
    .map(
      ([name, value]) =>
        `${name}="${value.replaceAll("\x1f", " ")}" replaces the -D warnings in .cargo/config.toml.`,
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
