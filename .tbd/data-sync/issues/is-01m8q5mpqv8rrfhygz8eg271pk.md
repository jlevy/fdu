---
type: is
id: is-01m8q5mpqv8rrfhygz8eg271pk
title: "Build the sdist on every stable Rust: warnings policy out of published manifests, no deprecated fetch_update, CI on stable and beta"
kind: bug
status: closed
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-08-14-fdu-release-packaging-python-api-polish.md
delegate: claude-code@vm
labels:
  - packaging
dependencies: []
parent_id: is-01m8q5m9wy9q5mes2t4rzzd8bx
hold: null
hold_until: null
created_at: 2026-11-30T21:26:43.195Z
updated_at: 2026-12-01T00:52:49.150Z
started_at: 2026-11-30T21:26:55.276Z
closed_at: 2026-12-01T00:52:49.150Z
close_reason: "Done in draft PR https://github.com/jlevy/fdu/pull/236 (commit 8cbbdd8b on claude/fdu-toolchain-modern), folded into the toolchain-floor PR rather than its own branch: published manifests deny no warnings (.cargo/config.toml and CI RUSTFLAGS do), fetch_update replaced by update/try_update now that the floor is 1.100, release inspector refuses warnings-denying manifests and shipped Cargo config or toolchain pins, and CI job sdist-newer-rust builds and installs the sdist on 1.100.0 and beta-2026-11-14 without RUSTFLAGS. Verified locally: sdist compiles warning-free on 1.100.0, 1.100.1, and 1.101.0-beta.4 and installs and passes public_smoke on 1.100.1 and beta."
resolution: null
duplicate_of: null
---
fdu 0.6.0's sdist and crates set [workspace.lints.rust] warnings = "deny" (and fdu-py repeats it). Rust 1.100 deprecates Atomic::fetch_update, called at crates/fdu-core/src/opened.rs:54 and counters.rs:1024, so pip/uv installs that fall back to the sdist fail after 89 s (plus an 839 MB toolchain maturin leaves in ~/.cache/puccinialin), and cargo install fdu fails the same way. Fix: keep -D warnings for contributors and CI (RUSTFLAGS in CI already; a repository cargo config locally), drop it from the published manifests; replace both fetch_update calls with an MSRV-compatible compare_exchange_weak loop (try_update is newer than MSRV 1.85); add a CI job that builds and installs the sdist on latest stable and beta without RUSTFLAGS. Branch claude/fdu-packaging-1-sdist-stable.
