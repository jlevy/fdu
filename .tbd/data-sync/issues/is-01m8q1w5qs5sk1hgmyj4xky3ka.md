---
type: is
id: is-01m8q1w5qs5sk1hgmyj4xky3ka
title: "Spike: import SCIP indexes and Lean .ilean as semantic joins"
kind: task
status: open
priority: 3
version: 1
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
labels:
  - structure
dependencies: []
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-11-30T20:20:53.622Z
updated_at: 2026-11-30T20:20:53.622Z
---
Read SCIP (scip crate 0.10.0, Rust 1.81) from rust-analyzer scip, Pyrefly --report-scip, and scip-typescript, and Lean .ilean v6, match documents to fdu file rows by path, and upgrade syntactic edges to resolved ones. Record and check the project identity each index was built from (lock files, configuration, toolchain, tree digest) so a stale index is labelled, never silently joined. Batch and opt-in.
