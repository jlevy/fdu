---
type: is
id: is-01m8r6x4kxxyxcwr6t19e3jd2b
title: "AGENTS.md toolchain instructions after #236: name all five cross-lint targets and install the pinned toolchain before cargo-deny"
kind: bug
status: closed
priority: 2
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
hold: null
hold_until: null
created_at: 2026-12-01T07:08:02.557Z
updated_at: 2026-12-01T08:32:10.184Z
started_at: 2026-12-01T07:08:05.736Z
closed_at: 2026-12-01T08:32:10.184Z
close_reason: "Fixed in draft PR #238 (https://github.com/jlevy/fdu/pull/238), commits 3f5b785d and 6b728f33: Platform-gated code points to the five-target install command; the toolchain is installed before cargo-deny (the old order fails with RUSTUP_AUTO_INSTALL=0); rustup and Node.js (package.json engines) prerequisites stated; target-owner described as removing build units; sdist-newer-rust's stable leg described as the pin, since every CI toolchain must clear the cool-off."
resolution: null
duplicate_of: null
---
Found verifying main at 6deb48af (#236) by following AGENTS.md literally on a fresh rustup home. (1) Platform-gated code tells a contributor to 'rustup target add x86_64-apple-darwin x86_64-pc-windows-msvc' before make cross-lint, two of the Makefile's five CROSS_TARGETS; cross-lint then silently skips i686, musl and aarch64, and make release-stability refuses to start. (2) Toolchain Versions lists 'cargo install cargo-deny' before 'rustup toolchain install'; it works only because rustup auto-installs the toolchain rust-toolchain.toml names when cargo runs inside the checkout, and fails outside one on a rustup with no default toolchain or with auto-install disabled. (3) The list assumes rustup and Node.js without saying so (package.json engines: node >=20; CI runs 24.18.0).
