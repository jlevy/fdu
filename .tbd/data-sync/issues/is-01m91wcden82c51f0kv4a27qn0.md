---
type: is
id: is-01m91wcden82c51f0kv4a27qn0
title: Qualify remaining TypeScript class and rest-parameter syntax admissions
kind: task
status: closed
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels:
  - structure
dependencies: []
parent_id: is-01m91rnsjxr31dab6g6wgwpejt
hold: null
hold_until: null
review: null
created_at: 2026-12-05T01:16:33.105Z
updated_at: 2026-12-05T01:49:11.860Z
started_at: 2026-12-05T01:18:08.190Z
closed_at: 2026-12-05T01:49:11.859Z
close_reason: "Exact PR #388 head 672b5c2a passes all 23 hosted checks, full native member replay and 29,308 admission outcomes across four held-out matrices. Astra C independently confirms no introduced regression. Separate inherited class modifier findings are addressed in next draft #392 under fdu-l12i."
resolution: null
duplicate_of: null
---
A differential run of 2,688 pinned Oxc 0.159 cases found 76 original TypeScript reference overadmissions for abstract field initializers and abstract generator implementations. Separate native probes also identify definite assignment assertions, named static prototype and a trailing comma after a rest parameter. Establish native syntax predicates and ordering independently, retain negative and positive cases, and rerun complete original member replay without treating semantic-only diagnostics as parser failures.

## Notes

Work has started from local 2aedbb25. Keep abstract-member and class field rules separate from formal rest trailing commas. Reuse native Oxc 0.159 accepted/refused (including decorator, auto-accessor, computed/static-key and filename) controls. Current B and A matrices are baselines, not exhaustive grammar claims.
