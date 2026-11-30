---
type: is
id: is-01m8q21wdyrr4ef51514vjmcaj
title: "Proposal: a tree under a node budget"
kind: task
status: open
priority: 3
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
labels:
  - needs-decision
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
created_at: 2026-11-30T20:24:00.702Z
updated_at: 2026-11-30T20:24:00.702Z
---
Plan B, awaiting the maintainer's decision. The tree view gains a node budget beside depth, breadth, row, and share bounds: expand the heaviest shown node first across levels until the budget is spent, each expanded node with an exact remainder (as fdu-knyw's bounded nodes). Unfiltered trees read maintained roll-ups at a cost in the budget. Corresponds to jlevy/fdu#215 F12.
