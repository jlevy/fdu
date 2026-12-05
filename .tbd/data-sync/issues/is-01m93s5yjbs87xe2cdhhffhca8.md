---
type: is
id: is-01m93s5yjbs87xe2cdhhffhca8
title: Qualify TSX single-parameter generic arrow admission
kind: bug
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m9041npr2dnnm5zcq82rsccb
hold: null
hold_until: null
created_at: 2026-12-05T18:59:04.389Z
updated_at: 2026-12-05T19:06:12.607Z
started_at: 2026-12-05T19:06:07.544Z
---
Independent TypeScript 5.9.3 replay for fdu-7t7x found four TSX native false admissions for a bare single generic arrow parameter, covering plain, async, parenthesized and class-field arrows. Pinned compiler refuses those controls while strict SWC admits them. Trailing comma, constraint and default positives agree. Preserve written AST and refusal outcomes. Keep this existing non-empty parameter ambiguity separate from the empty declaration type-parameter work.

## Notes

The complete 1,138-case scouting receipt found 18 pre-existing TSX false admissions for a single bare named parameter, including const/out modifiers. Trailing commas, second parameters, constraints, and defaults supply matching controls. Ordinary TS, MTS and CTS remain separate. Preserve complete accepted output and refusal evidence. See typescript-empty-declaration-parameters/findings.md. This is separate from fdu-7t7x and fdu-oyrg.
