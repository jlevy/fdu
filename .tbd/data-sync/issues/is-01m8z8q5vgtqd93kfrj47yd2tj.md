---
type: is
id: is-01m8z8q5vgtqd93kfrj47yd2tj
title: Replay annotated Python functions on the complete FDU example
kind: task
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
  - python
dependencies: []
parent_id: is-01m8q1w4q81cxzr1g2532p2ct0
hold: null
hold_until: null
review: null
created_at: 2026-12-04T00:54:25.391Z
updated_at: 2026-12-04T01:44:04.599Z
started_at: 2026-12-04T00:54:52.819Z
closed_at: 2026-12-04T01:44:04.598Z
close_reason: "Draft #291 passed independent Astra review and standard CI 47240603527 on 8c7c5342. Rust observer replays all three CPython declarations in the complete pinned FDU example."
resolution: null
duplicate_of: null
---
Extend the test-only declaration consumer to recognize simple qualified annotations, return unions, and named or empty-call defaults. Compare all native declaration, name, header and parent spans on the pinned FDU rollup adapter at every byte split. Refuse malformed or unsupported signatures instead of claiming later entities.
