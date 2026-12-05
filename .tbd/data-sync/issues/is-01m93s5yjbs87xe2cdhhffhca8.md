---
type: is
id: is-01m93s5yjbs87xe2cdhhffhca8
title: Qualify TSX single-parameter generic arrow admission
kind: bug
status: in_progress
priority: 2
version: 7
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
updated_at: 2026-12-05T21:02:37.461Z
started_at: 2026-12-05T19:06:07.544Z
---
Independent TypeScript 5.9.3 replay for fdu-7t7x found four TSX native false admissions for a bare single generic arrow parameter, covering plain, async, parenthesized and class-field arrows. Pinned compiler refuses those controls while strict SWC admits them. Trailing comma, constraint and default positives agree. Preserve written AST and refusal outcomes. Keep this existing non-empty parameter ambiguity separate from the empty declaration type-parameter work.

## Notes

Integrated #450 4a96c50c now rejects the reviewed bare TSX generic-arrow cases without treating commas inside comments as syntax, and preserves actual separators, constraints and defaults. Prior independent 1,561-case proof corrected 65 tested false admissions. Combined 67 native tests, 27 Node groups, Clippy and 622 registered TS/TSX originals pass locally. Wait for exact independent follow-up, full make check, hosted CI and marked disposition before closing.
