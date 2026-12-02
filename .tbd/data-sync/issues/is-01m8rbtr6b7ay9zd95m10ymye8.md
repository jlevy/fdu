---
type: is
id: is-01m8rbtr6b7ay9zd95m10ymye8
title: cargo-target.test.mjs passes vacuously when cargo is unavailable in the supply-chain job
kind: bug
status: in_progress
priority: 2
version: 2
delegate: claude-code@vm
labels: []
dependencies: []
hold: null
hold_until: null
created_at: 2026-12-01T08:34:07.179Z
updated_at: 2026-12-02T02:43:22.935Z
started_at: 2026-12-02T02:43:22.935Z
---
In CI's supply-chain job (no Rust installed), scripts/cargo-target.test.mjs's cargo calls trigger a rustup auto-install of the pinned toolchain outside the SHA-pinned action. When that install fails (seen in run 46603593266: 'bad checksum for cached download' / 'detected conflict: bin/cargo'), the tests fall back silently, so assertions such as 'the scripts find the build where CARGO_TARGET_DIR put it' pass whether or not cargo answered. Fix: either run these tests only where the pinned toolchain is installed (as #238 did for target-owner.test.mjs), or make a missing cargo a failure rather than a fallback. Found while verifying the Rust 1.100 upgrade (PR #238).
