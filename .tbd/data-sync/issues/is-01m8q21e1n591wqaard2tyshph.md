---
type: is
id: is-01m8q21e1n591wqaard2tyshph
title: Subtree and literal path-prefix scope in the opened selection filter
kind: task
status: in_progress
priority: 2
version: 15
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: antigravity-7b791e1d@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01mb4m7t5z1a3q1vs3157h3z17
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T20:23:45.973Z
updated_at: 2026-12-31T01:27:50.092Z
started_at: 2026-11-30T23:08:56.905Z
---
Plan B U6. EntrySelection.under: Option<PortablePath>. Flat and Aggregate seek the subtree's key range in path order; reports start their walk at that directory; unfiltered summaries and tallies read its maintained roll-up. Python field; the CLI already scopes by path. Verified: equals an ancestor predicate over the whole root, with work proportional to the subtree.

## Notes

2026-11-30: Absorbs ledger gap G10. Literal portable-path prefix on unified Filter: trailing '/' names a subtree; non-trailing admits matching path prefixes; incomplete percent-escape refused. Flat/Aggregate range-seek portable_entries; Report starts at deepest directory; unfiltered subtree summary reads maintained roll-up.

2026-12-30 (#516 Track A 2.2): Implement directly as Filter::prefix with fdu-2lvx in 0.9.0 (also reused by fdu-x6ls Track B.1 graph export).
