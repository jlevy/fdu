---
type: is
id: is-01m8qevtqxnt0rrrwqcxtzstp8
title: "Adopt let chains: collapse nested if-lets and remove the collapsible_if allow"
kind: chore
status: closed
priority: 3
version: 3
spec_path: docs/project/specs/active/plan-2026-08-09-fdu-rust-engineering-quality.md
delegate: claude-code@vm
labels:
  - rust
dependencies: []
parent_id: is-01kzky6vqxwd47xz3we21s86zq
hold: null
hold_until: null
created_at: 2026-12-01T00:07:53.853Z
updated_at: 2026-12-01T03:27:42.741Z
started_at: 2026-12-01T03:27:42.193Z
closed_at: 2026-12-01T03:27:42.741Z
close_reason: "Done on PR #236 in 527402bc (review A3): both collapsible_if allows removed, clippy --fix applied to every site incl. merged main code; make check and make cross-lint clean on all five CROSS_TARGETS at e1974703; CI run 46566081999 green."
resolution: null
duplicate_of: null
---
The toolchain-floor change (branch claude/fdu-toolchain-modern) raised rust-version to 1.100, past Rust 1.88's `if let` chains. Clippy's `collapsible_if` then asks for every nested `if let ... { if ... }` to be collapsed into one let chain: 62 sites across fdu-core, fdu, and their tests on clippy 1.100. That PR kept the rewrite out (style churn, not part of the floor change) and set `collapsible_if = "allow"` in `[workspace.lints.clippy]` and in crates/fdu-py/Cargo.toml's repeated lint table, with a comment naming this bead.

Do: remove both allows, run `cargo clippy --fix --allow-dirty --all-targets --all-features` (and `make cross-lint` for platform-gated sites), review each collapsed chain for readability (keep a nested `if` with `#[expect(clippy::collapsible_if, reason = ...)]` only where the nesting carries meaning, e.g. a comment between the two conditions), `cargo fmt`, `make check`. One focused PR; no behavior change. Done when both allows are gone and clippy is clean on every CROSS_TARGETS target.
