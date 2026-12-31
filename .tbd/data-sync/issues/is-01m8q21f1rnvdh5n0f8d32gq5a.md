---
type: is
id: is-01m8q21f1rnvdh5n0f8d32gq5a
title: Symlink and other-leaf counts in RollUpSummary
kind: task
status: in_progress
priority: 2
version: 10
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: antigravity-7b791e1d@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01mb3tesn2q957p4tq30z4fnck
  - type: blocks
    target: is-01mb4m7t5z1a3q1vs3157h3z17
  - type: blocks
    target: is-01m8q1t9chv65krez4d1w50hj8
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T20:23:47.000Z
updated_at: 2026-12-31T04:50:12.821Z
started_at: 2026-12-01T02:02:31.264Z
---
Plan B U8. RollUpSummary gains symlinks and others in both partitions, maintained by the same ancestor merge as files; report summary rows and tree nodes carry them in machine output (schema bump); text unchanged. Priced on the ancestor-merge path before merge (fdu-2ig2's lesson). Verified by the reference model against a walk after every generated step.

## Notes

Implemented on Layer 2 branch feat/roadmap-2-unified-filter (PR #522, commit 16138c0a2, GitHub Stack #521). Local make check and make cross-lint passed; awaiting CI 21/21 and PR merge before closing.
