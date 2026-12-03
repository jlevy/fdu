---
type: is
id: is-01m8wjvwdxhxh7rg4z405m2nmj
title: "PR #229 E4: Complete per-kind accuracy targets and facet rollups"
kind: task
status: closed
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies:
  - type: blocks
    target: is-01m8q1w3b40gpyej8z0r9htgzd
parent_id: is-01m8qbdg4t3baejwn1a0g76sem
hold: null
hold_until: null
review: null
created_at: 2026-12-02T23:54:02.044Z
updated_at: 2026-12-03T18:13:09.886Z
started_at: 2026-12-03T17:38:43.058Z
closed_at: 2026-12-03T18:13:09.884Z
close_reason: "The accuracy qualification and rollup design in #270 passed all 21 exact CI jobs at d55c270a (47167943699) and Astra Review B. The 11 candidate tests include absent, sparse, failing and stale measurement cases. Production label generation and corpus replay remain in fdu-mxr2. https://github.com/jlevy/fdu/pull/270#issuecomment-7387425126"
resolution: null
duplicate_of: null
---
Track independent Astra finding E4. Evidence and proposed fix: https://github.com/jlevy/fdu/pull/229#issuecomment-7362479480.

## Notes

Draft #270 at d55c270a specifies thresholds for all 19 kinds and preregistered independent denominators. Its 11 candidate tests exercise missing, sparse and failing cells. After Astra A, the plan is read explicitly as UTF-8 and the CP1252 simulation passes. Production generator replay is fdu-mxr2. https://github.com/jlevy/fdu/pull/270
