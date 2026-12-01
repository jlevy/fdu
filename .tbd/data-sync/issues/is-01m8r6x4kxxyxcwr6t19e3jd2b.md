---
type: is
id: is-01m8r6x4kxxyxcwr6t19e3jd2b
title: "AGENTS.md toolchain instructions after #236: name all five cross-lint targets and install the pinned toolchain before cargo-deny"
kind: bug
status: in_progress
priority: 2
version: 2
delegate: claude-code@vm
labels: []
dependencies: []
hold: null
hold_until: null
created_at: 2026-12-01T07:08:02.557Z
updated_at: 2026-12-01T07:08:05.737Z
started_at: 2026-12-01T07:08:05.736Z
---
Found verifying main at 6deb48af (#236) by following AGENTS.md literally on a fresh rustup home. (1) Platform-gated code tells a contributor to 'rustup target add x86_64-apple-darwin x86_64-pc-windows-msvc' before make cross-lint, two of the Makefile's five CROSS_TARGETS; cross-lint then silently skips i686, musl and aarch64, and make release-stability refuses to start. (2) Toolchain Versions lists 'cargo install cargo-deny' before 'rustup toolchain install'; it works only because rustup auto-installs the toolchain rust-toolchain.toml names when cargo runs inside the checkout, and fails outside one on a rustup with no default toolchain or with auto-install disabled. (3) The list assumes rustup and Node.js without saying so (package.json engines: node >=20; CI runs 24.18.0).
