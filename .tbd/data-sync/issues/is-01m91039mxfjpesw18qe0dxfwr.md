---
type: is
id: is-01m91039mxfjpesw18qe0dxfwr
title: Qualify authored CommonJS export assignments and local anchors
kind: task
status: closed
priority: 2
version: 6
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex-js-ts
labels:
  - structure
dependencies: []
parent_id: is-01m90swrghnyrs209f95c4hhtn
hold: null
hold_until: null
review: null
created_at: 2026-12-04T17:02:14.172Z
updated_at: 2026-12-04T18:01:05.422Z
started_at: 2026-12-04T17:02:29.321Z
closed_at: 2026-12-04T18:01:05.422Z
close_reason: null
resolution: null
duplicate_of: null
---
Compare independent TypeScript and Oxc projections of authored top-level CommonJS export writes and unique direct same-file RHS declaration anchors on the entire pinned ESLint lib source cohort. Explicitly account for wrapper shadowing, plus alias, dynamic and unavailable cases. Scope occurrences and lexical anchors independently from runtime export-object identity or final values.

## Notes

Exact #358 324b26db in formal continuation stack #357. Both independent checks cleared, and hosted CI completed with 23 passes and two skips. Pinned original ESLint evidence is exact for 392 files, 394 authored assignments, 799 member facts and 175 lexical anchors. Public/runtime resolution remains separate.
