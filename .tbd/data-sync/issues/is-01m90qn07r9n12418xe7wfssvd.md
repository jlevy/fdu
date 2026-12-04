---
type: is
id: is-01m90qn07r9n12418xe7wfssvd
title: Qualify qualified and subscripted Python class bases
kind: task
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m9041mvsdka6k0gpw8tbg00c
hold: null
hold_until: null
review: null
created_at: 2026-12-04T14:34:37.174Z
updated_at: 2026-12-04T15:15:23.877Z
started_at: 2026-12-04T14:48:42.359Z
closed_at: 2026-12-04T15:15:23.876Z
close_reason: "Draft #338 5c3aa7c7 passed all hosted checks and Astra follow-up. CPython and Ruff matched 832/832 written class-base records across 377 original files, including 26 attributes and 27 subscribed bases. Expanded library QA remains fdu-ufc5; actual linked targets remain in graph qualification."
resolution: null
duplicate_of: null
---
Extend scoped class-base qualification beyond simple Name loads. The same pinned inventories contain exactly 26 Attribute bases and 27 Subscript bases outside the first lookup-class comparison. Compare original expression spans, authored dotted receiver segments, type-argument envelope and lookup of the receiver where expressible. Keep dynamic calls/operators and runtime imported-member resolution explicit; do not treat unsupported compound expressions as a zero or a resolved entity.
