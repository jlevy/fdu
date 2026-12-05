---
type: is
id: is-01m93s5yjbs87xe2cdhhffhca8
title: Qualify TSX single-parameter generic arrow admission
kind: bug
status: in_progress
priority: 2
version: 5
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
updated_at: 2026-12-05T19:29:39.939Z
started_at: 2026-12-05T19:06:07.544Z
---
Independent TypeScript 5.9.3 replay for fdu-7t7x found four TSX native false admissions for a bare single generic arrow parameter, covering plain, async, parenthesized and class-field arrows. Pinned compiler refuses those controls while strict SWC admits them. Trailing comma, constraint and default positives agree. Preserve written AST and refusal outcomes. Keep this existing non-empty parameter ambiguity separate from the empty declaration type-parameter work.

## Notes

The 1,138-case scouting receipt found 18 earlier TSX single-parameter arrow false admissions, including const/out modifiers. #450’s new empty-declaration admission also exposes false admission of two composed bare-arrow controls in both profiles. An actual trailing comma, a constraint, and a default retain compiler admission in the composition tests. A comma in a comment does not. See typescript-empty-declaration-implementation/composition-450/summary-v2.json. A bounded source-aware repair is underway. Keep fdu-7t7x blocked on both composition root causes.
