---
type: is
id: is-01m8q21f1rnvdh5n0f8d32gq5a
title: Symlink and other-leaf counts in RollUpSummary
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T20:23:47.000Z
updated_at: 2026-12-01T02:02:31.264Z
started_at: 2026-12-01T02:02:31.264Z
---
Plan B U8. RollUpSummary gains symlinks and others in both partitions, maintained by the same ancestor merge as files; report summary rows and tree nodes carry them in machine output (schema bump); text unchanged. Priced on the ancestor-merge path before merge (fdu-2ig2's lesson). Verified by the reference model against a walk after every generated step.
