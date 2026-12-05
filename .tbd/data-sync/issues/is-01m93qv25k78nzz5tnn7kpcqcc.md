---
type: is
id: is-01m93qv25k78nzz5tnn7kpcqcc
title: Qualify empty TypeScript declaration type-parameter admission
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
created_at: 2026-12-05T18:35:39.055Z
updated_at: 2026-12-05T19:06:11.980Z
started_at: 2026-12-05T19:06:07.531Z
---
Pinned TypeScript 5.9.3 admits nine empty function declaration type-parameter controls that native SWC Next refuses. Reproduce the distinct declaration diagnostic and AST witness separately from type arguments (fdu-lkpz). Cover functions, classes, interfaces, aliases, signatures, arrows and TSX grammar ambiguities before establishing scope. Require exact pinned reference records and outcomes and no widening of malformed controls. Preserve file admission and graph owner/range records. Baseline evidence is typescript-empty-non-jsx-type-arguments/baseline.json, context emptyTypeParameterControl.

## Notes

Independent pinned scoping at #448 used 1,138 controls and 3,414 bounded probe invocations. There are 308 exact projections, 357 matching refusals, 455 false refusals and 18 separate TSX arrow false admissions. Of the false refusals, 445 are candidate empty declaration cases, six are the existing U+200B lexer gap and four have an unrelated ambient-body boundary. Require the witnessed empty declaration AST node, exact diagnostic and bounded closer, plus the TSX adjacent-comment guard. Keep empty generic arrow refusals. Raw records and 306 selected controls are in typescript-empty-declaration-parameters/findings.md on task evidence storage. Isolated implementation underway.
