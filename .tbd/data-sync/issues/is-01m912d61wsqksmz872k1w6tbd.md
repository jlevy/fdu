---
type: is
id: is-01m912d61wsqksmz872k1w6tbd
title: Join retained Python imported bases to captured class nodes
kind: task
status: in_progress
priority: 1
version: 7
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8x2dmek62mj5pkmafe1yxtb
child_order_hints:
  - is-01m912ypknnqf5d2r1tpp3vvxw
  - is-01m9154ned5ttz9wkjjreqfayp
  - is-01m91575q75msnpr0sbdf4zzf2
  - is-01m9175v31y4931a3apfs975m5
hold: null
hold_until: null
created_at: 2026-12-04T17:42:35.323Z
updated_at: 2026-12-04T19:05:57.600Z
started_at: 2026-12-04T17:47:55.034Z
---
Join direct Python from-import base identities to exported classes from the same immutable capture. Use explicit import roots, qualify source discovery independently with the CPython file finder, require verified file keys and unique class anchors, and keep missing, ambiguous, external, and out-of-scope cases explicit. Start with the exact FDU package and Metabrowser source cohorts whose graphs now preserve every base; preserve ordinary and unlinked graph behavior. Never follow runtime loaders, re-exports, extension modules or imports outside the declared captured scope.

## Notes

Preflight matched each original base range in the existing standalone import and retained graph receipts. There are 22 candidate captured target identities, one from the FDU package and 21 from Metabrowser. This does not yet verify edges emitted by FDU. Independent review is specifying completeness for the declared source import roots, exact captured target qualification, and conservative cycle behavior.
