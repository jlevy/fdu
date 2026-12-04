---
type: is
id: is-01m8z9a7tm50yw8jrn7wxb2m03
title: Replay Lean declarations over the shared lexical stream
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
  - lean
dependencies: []
parent_id: is-01m8q1v9mm7d15kzg61f3rfs1s
hold: null
hold_until: null
created_at: 2026-12-04T01:04:50.003Z
updated_at: 2026-12-04T01:05:36.504Z
started_at: 2026-12-04T01:05:36.503Z
---
Compare five source-declared names and original byte spans over existing standalone Lean fixtures with native Lean syntax. Use a bounded test-only observer of committed fragments. Verify chunk invariance, identical counting, tactic and macro exclusion, conservative literal closure, and explicit loss. Broader Lean syntax, Mathlib imports and production registration remain in the parent.
