---
type: is
id: is-01m90zfqz5z9fqck8ghz3a3jj6
title: Qualify Oxc alias type-parameter reference identities
kind: task
status: closed
priority: 1
version: 7
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m9041npr2dnnm5zcq82rsccb
child_order_hints:
  - is-01m910pja3ma92h7eqn5kgkrm6
hold: null
hold_until: null
review: null
review_changed_at: 2026-12-04T17:47:17.273Z
created_at: 2026-12-04T16:51:33.477Z
updated_at: 2026-12-04T17:47:17.273Z
started_at: 2026-12-04T16:53:34.382Z
closed_at: 2026-12-04T17:47:17.272Z
close_reason: null
resolution: null
duplicate_of: null
---
Implement an independent Oxc AST candidate for alias-owned generic parameter identity at authored alias RHS reference roots, using #349 isolated TypeScript compiler receipts only as comparison evidence. Inspect and define exact scope first; distinguish function or method generics, mapped and infer scopes, qualified namespace roots, imports, duplicate names, and original byte anchors. Preserve all 1618 rows across 403 originals and retain other compiler bindings separately. Add held-out controls, five pinned replays, QA runbook and CI wiring. No project/module/runtime resolution or production graph admission claim.

## Notes

Draft #354 exact 89e8b5e3: Astra senior and independent correctness reviews rechecked the nested conditional infer fix and found no remaining blockers. Hosted CI completed with 23 passes and two skips. Exact coverage is 403 original files, 1,618 reference roots, 39 alias type-parameter anchors. The TypeScript direct declaration lane remains separate in #360 and the public graph still needs its gates.
