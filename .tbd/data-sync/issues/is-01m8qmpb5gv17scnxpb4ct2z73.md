---
type: is
id: is-01m8qmpb5gv17scnxpb4ct2z73
title: "PR #236 A4: correct the claim that cargo install fdu 0.6.0 fails on Rust 1.100"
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
created_at: 2026-12-01T01:49:45.520Z
updated_at: 2026-12-01T01:49:51.612Z
started_at: 2026-12-01T01:49:51.612Z
---
Medium. CHANGELOG.md:22, scripts/release/inspect_artifacts.py:112, tests/release/test_inspect_artifacts.py:132, AGENTS.md:200. Cargo caps lints for registry packages. Review: https://github.com/jlevy/fdu/pull/236#issuecomment-7297589523 (PR #236).
