---
type: is
id: is-01m91jgdam2kvmf20jvszgxbpf
title: Align inherited TypeScript decorated declaration and module admission cases
kind: task
status: in_progress
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m91e8thnv72hdpvt2qeqqq6z
child_order_hints:
  - is-01m91mtb4m6y494pvj63et68n9
hold: null
hold_until: null
created_at: 2026-12-04T22:23:58.289Z
updated_at: 2026-12-04T23:04:20.883Z
started_at: 2026-12-04T22:43:43.531Z
---
Qualify pinned Oxc refusal and scoped authored results for inherited cases observed by Astra at base 4dcc6881: @dec abstract declare class, export default @dec declare class, declare @dec class, quoted modules without declare, and top-level await using in .cts. Preserve the tested valid decorator and ambient contexts from #377. Retain each case’s output and diagnose whether it is a supported dialect or an explicit refusal.

## Notes

Draft #381 (43e4dba9) aligns decorator/modifier boundaries, quoted modules and await-using scope in the TS and Oxc reference providers. Thirty-one test groups passed with pinned providers and preserved native admission controls. All 391 frozen tbd files retained 2,005 interface members and zero enums; native syntax accepted all originals. Exact native extraction and independent senior review pending.
