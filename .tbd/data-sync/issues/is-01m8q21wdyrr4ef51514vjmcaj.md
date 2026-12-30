---
type: is
id: is-01m8q21wdyrr4ef51514vjmcaj
title: A tree under a node budget, decided as Q16
kind: task
status: open
priority: 3
version: 8
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: null
labels: []
dependencies:
  - type: blocks
    target: is-01m8r2wr8mmtbk9qp4y1jqg7vy
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T20:24:00.702Z
updated_at: 2026-12-30T15:54:38.182Z
started_at: 2026-12-01T02:10:36.221Z
---
Plan B, decided 2026-12-01 as Q16 (as recommended); its name is chosen beside --depth, --breadth, and --limit. The tree view gains a node budget beside depth, breadth, row, and share bounds: expand the heaviest shown node first across levels until the budget is spent, each expanded node with an exact remainder (as fdu-knyw's bounded nodes). Unfiltered trees read maintained roll-ups at a cost in the budget. Corresponds to jlevy/fdu#215 F12. Adds a bound to TreeDisplayLimits after the public-types step (fdu-o7xt).
