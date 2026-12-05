---
type: is
id: is-01m93s5yjbs87xe2cdhhffhca8
title: Qualify TSX single-parameter generic arrow admission
kind: bug
status: in_progress
priority: 2
version: 6
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies:
  - type: blocks
    target: is-01m93qv25k78nzz5tnn7kpcqcc
parent_id: is-01m9041npr2dnnm5zcq82rsccb
hold: null
hold_until: null
created_at: 2026-12-05T18:59:04.389Z
updated_at: 2026-12-05T19:53:09.310Z
started_at: 2026-12-05T19:06:07.544Z
---
Independent TypeScript 5.9.3 replay for fdu-7t7x found four TSX native false admissions for a bare single generic arrow parameter, covering plain, async, parenthesized and class-field arrows. Pinned compiler refuses those controls while strict SWC admits them. Trailing comma, constraint and default positives agree. Preserve written AST and refusal outcomes. Keep this existing non-empty parameter ambiguity separate from the empty declaration type-parameter work.

## Notes

A scoped patch against #450 a7f68c69 has been applied in the coordinator’s dedicated worktree. A fresh 1,561-case replay corrects all 65 tested TypeScript TSX generic-arrow false admissions (18 retained plus 47 new), with 1,088 full exact projections and 463 joint refusals. Ten existing unrelated false refusals are unchanged, as are all strict-mode results. Three accepted empty-declaration composition variants match complete projections. Native tests (67), Node tests (18), formatting, and scoped Clippy pass. Raw receipts and patch digest are under typescript-tsx-generic-arrow-admission. Keep this open pending integration with fdu-01f8, exact independent follow-up, and full local and hosted gates.
