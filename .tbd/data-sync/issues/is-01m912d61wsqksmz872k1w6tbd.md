---
type: is
id: is-01m912d61wsqksmz872k1w6tbd
title: Join retained Python imported bases to captured class nodes
kind: task
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8x2dmek62mj5pkmafe1yxtb
hold: null
hold_until: null
created_at: 2026-12-04T17:42:35.323Z
updated_at: 2026-12-04T17:47:55.035Z
started_at: 2026-12-04T17:47:55.034Z
---
Join direct Python from-import base identities to exported classes from the same immutable capture. Use explicit import roots, qualify source discovery independently with the CPython file finder, require verified file keys and unique class anchors, and keep missing, ambiguous, external, and out-of-scope cases explicit. Start with the exact FDU package and Metabrowser source cohorts whose graphs now preserve every base; preserve ordinary and unlinked graph behavior. Never follow runtime loaders, re-exports, extension modules or imports outside the declared captured scope.
