---
type: is
id: is-01m8qmp9smepm21w8mt8kzadhc
title: "PR #236 A1: test that rust-version equals the rust-toolchain.toml pin"
kind: bug
status: in_progress
priority: 2
version: 2
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qmp9bbpxg46a1t8j1cr11q
hold: null
hold_until: null
created_at: 2026-12-01T01:49:44.115Z
updated_at: 2026-12-01T01:49:50.879Z
started_at: 2026-12-01T01:49:50.879Z
---
Medium. Cargo.toml:7, rust-toolchain.toml:2, AGENTS.md:182-197. Floor == pin retired the MSRV gate but nothing checks it. Add release test beside pinned_toolchain() in tests/release/test_metadata.py. Review: https://github.com/jlevy/fdu/pull/236#issuecomment-7297589523 (PR #236).
