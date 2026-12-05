---
type: is
id: is-01m931bnp93hqzk6hnayg00fvj
title: Match the TypeScript JSX lexer’s empty-argument trivia
kind: bug
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m92shd48w6j2pdy5z5pkpzbx
hold: null
hold_until: null
created_at: 2026-12-05T12:02:46.089Z
updated_at: 2026-12-05T12:09:15.435Z
started_at: 2026-12-05T12:09:15.434Z
---
Nine independent TSX follow-up rows isolate one pre-existing over-refusal: TypeScript 5.9.3 admits U+200B within empty JSX type arguments, while both #442 before and after A1 refuse. Qualify exact compiler lexer trivia without widening other JSX escapes or changing prior output modes. Keep relative byte spans, scanner errors and adjacent line-comment regressions visible.
