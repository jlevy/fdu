---
type: is
id: is-01m8z7svxxhpk1ny1nphzw1qkx
title: Replay bounded Rust function names on the shared lexer and native spans
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
  - rust
dependencies: []
parent_id: is-01m8s31y6bb4y0wg9dhdm4q7x1
hold: null
hold_until: null
created_at: 2026-12-04T00:38:24.956Z
updated_at: 2026-12-04T00:43:35.510Z
started_at: 2026-12-04T00:43:35.509Z
---
Compare bounded test-only Rust function name and raw-identifier spans from committed lexer fragments against rust-analyzer on a small fixture and the supported prefix of admission.rs. Verify fragment split stability, suppression of string/comment/macro lookalikes, and explicit caps. Keep production Rust extraction and corpus qualification in the parent.
