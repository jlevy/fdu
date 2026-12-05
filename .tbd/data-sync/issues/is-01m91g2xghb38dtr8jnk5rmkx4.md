---
type: is
id: is-01m91g2xghb38dtr8jnk5rmkx4
title: Align ambient TypeScript using declaration admission
kind: task
status: closed
priority: 2
version: 6
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
child_order_hints:
  - is-01m93wkc6s0pm01s4s7tje8hv1
  - is-01m93wkczgdt2jyeha5v16ya4t
hold: null
hold_until: null
review: null
created_at: 2026-12-04T21:41:38.951Z
updated_at: 2026-12-05T19:58:50.862Z
started_at: 2026-12-04T21:59:46.117Z
closed_at: 2026-12-04T22:59:56.301Z
close_reason: "Draft #377 exact head 644b0f58 passed all 23 hosted checks and both independent corrective reviews. Related inherited grammar gaps continue in fdu-r37w."
resolution: null
duplicate_of: null
---
Two base-inherited disagreements surfaced in the independent review of PR #375. TypeScript syntactic diagnostics admit declare using x = foo in a .ts source while both Oxc versions refuse. In a .d.ts source, TypeScript and Oxc 0.95 admit using x = foo while native Oxc 0.159 refuses an ambient using declaration. Preserve valid non-ambient using and for-of cases, cover explicit and inherited ambient scopes, and keep the interface and enum original denominators. Track separately from the corrected initializer and contextual identifier cases in fdu-g3fy.

## Notes

Draft #377 is at 644b0f58. Astra Reviews A and B identified two introduced ambient-scope issues and independently confirmed the fixes in a76e712e and 644b0f58. Twenty-seven reference test groups pass. The recheck used a native Oxc syntax probe for 19 held-out cases, with three other malformed cases verified present at base. Inherited grammar issues are tracked in fdu-r37w. Exact hosted comparison remains pending.
