---
type: is
id: is-01m90zfqz5z9fqck8ghz3a3jj6
title: Qualify Oxc alias type-parameter reference identities
kind: task
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m9041npr2dnnm5zcq82rsccb
hold: null
hold_until: null
created_at: 2026-12-04T16:51:33.477Z
updated_at: 2026-12-04T16:53:34.383Z
started_at: 2026-12-04T16:53:34.382Z
---
Implement an independent Oxc AST candidate for alias-owned generic parameter identity at authored alias RHS reference roots, using #349 isolated TypeScript compiler receipts only as comparison evidence. Inspect and define exact scope first; distinguish function or method generics, mapped and infer scopes, qualified namespace roots, imports, duplicate names, and original byte anchors. Preserve all 1618 rows across 403 originals and retain other compiler bindings separately. Add held-out controls, five pinned replays, QA runbook and CI wiring. No project/module/runtime resolution or production graph admission claim.
