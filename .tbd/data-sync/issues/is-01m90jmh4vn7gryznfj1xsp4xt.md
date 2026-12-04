---
type: is
id: is-01m90jmh4vn7gryznfj1xsp4xt
title: Qualify authored Python 3.12 type parameter declarations
kind: task
status: closed
priority: 1
version: 8
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m9041mvsdka6k0gpw8tbg00c
hold: null
hold_until: null
review: null
created_at: 2026-12-04T13:06:58.842Z
updated_at: 2026-12-04T13:59:46.773Z
started_at: 2026-12-04T13:07:13.827Z
closed_at: 2026-12-04T13:59:46.772Z
close_reason: "PR #327 2e3c6cc9 passed independent exact 118-record, five-file replay and all 23 hosted checks, including the pinned native artifact. Wider Python resolution remains under fdu-rykh and fdu-xhmz."
resolution: null
duplicate_of: null
---
Project PEP 695 class, function and type-alias type parameter declarations from original bytes, compare with CPython 3.12.13, prove positive real-source coverage and reject Python 3.13 defaults. Keep inference and resolution separate. Isolated Python proof lane only; no shared workflow edits.

## Notes

Formal draft #327 at d2e7d11c. Native candidate and independent CPython 3.12.13 oracle match all 118 written type parameter records across five pinned originals. Independent review also passed 38 held-out sources (32 exact, six complete refusals). The four pinned cohorts retain their 12,016 signatures and 23,389 parameters across 629 originals. The current draft now includes the exact-count hosted gate and field reference. Final hosted CI and restacking after the lower TypeScript grammar fix remain pending. Production extraction is tracked separately.
