---
type: is
id: is-01m8q21d6x5kqsbkcdf8m1gk5v
title: Select by registry kind, family, and group
kind: task
status: in_progress
priority: 2
version: 8
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: antigravity-7b791e1d@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01mb4m7t5z1a3q1vs3157h3z17
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T20:23:45.116Z
updated_at: 2026-12-31T04:50:10.435Z
started_at: 2026-12-01T02:02:31.298Z
---
Plan B U2 / #516 Track A 2.2 (Q1, Q25). Add kind_ids, family_ids, and group_ids classification predicates directly on unified Filter (union across all supplied IDs; regular files only per Q25) across Rust, Python, and CLI, evaluated on Flat, Aggregate, Report, and graph export. Verified: summary under kind_ids=[k] equals the types row for k, and summary under group_ids=[g] matches the sum of types rows in group g.

## Notes

Implemented on Layer 2 branch feat/roadmap-2-unified-filter (PR #522, commit 16138c0a2, GitHub Stack #521). Local make check and make cross-lint passed; awaiting CI 21/21 and PR merge before closing.
