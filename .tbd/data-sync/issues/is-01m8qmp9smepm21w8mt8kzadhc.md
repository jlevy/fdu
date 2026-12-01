---
type: is
id: is-01m8qmp9smepm21w8mt8kzadhc
title: "PR #236 A1: test that rust-version equals the rust-toolchain.toml pin"
kind: bug
status: closed
priority: 2
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qmp9bbpxg46a1t8j1cr11q
hold: null
hold_until: null
created_at: 2026-12-01T01:49:44.115Z
updated_at: 2026-12-01T03:27:38.331Z
started_at: 2026-12-01T01:49:50.879Z
closed_at: 2026-12-01T03:27:38.331Z
close_reason: "fixed in 657a5e1a: test_the_minimum_supported_rust_is_the_pinned_toolchain holds rust-version to the pin; negative check (rust-version 1.99) fails it. Head e1974703, CI run 46566081999 green. Dispositions: https://github.com/jlevy/fdu/pull/236#issuecomment-7299717654"
resolution: null
duplicate_of: null
---
Medium. Cargo.toml:7, rust-toolchain.toml:2, AGENTS.md:182-197. Floor == pin retired the MSRV gate but nothing checks it. Add release test beside pinned_toolchain() in tests/release/test_metadata.py. Review: https://github.com/jlevy/fdu/pull/236#issuecomment-7297589523 (PR #236).
