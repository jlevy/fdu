---
type: is
id: is-01m8q21tt18ec7s67ehmh547db
title: "Proposal: extensions view level (raw, logical, canonical); maintained keys by measurement"
kind: task
status: in_progress
priority: 3
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels:
  - needs-decision
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T20:23:59.040Z
updated_at: 2026-12-01T02:10:36.219Z
started_at: 2026-12-01T02:10:36.219Z
---
Plan B U4, awaiting the maintainer's decision. The extensions view gains level: raw | logical | canonical (raw default; --extension-level; a Python field), answered by the walk first. Maintaining canonical keys is bounded by the registry; logical keys (kind id plus logical extension) only if measured cardinality on real trees bounds them. Corresponds to jlevy/fdu#215 F10.
