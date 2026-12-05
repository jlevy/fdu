---
type: is
id: is-01m930pehat15kvhxqm6hv7qjr
title: Match TypeScript class roles across await and yield line breaks
kind: bug
status: in_progress
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m92shd48w6j2pdy5z5pkpzbx
hold: null
hold_until: null
created_at: 2026-12-05T11:51:10.633Z
updated_at: 2026-12-05T18:55:33.134Z
started_at: 2026-12-05T11:54:02.491Z
---
Independent TypeScript 5.9.3 AST controls distinguish computed member keys, ordinary method returns, async methods, generators and static blocks at await/yield line breaks. Some are syntactic refusals; others use a class declaration where a same-line operand is a class expression. Require original spans and roles in both directions, and include LF, CRLF, U+2028/U+2029, comment trivia and TS/TSX. The retained 468-case replay has eight older disagreements. Evaluate frontend AST recovery before changing diagnostic filters because admission alone can still emit the wrong class role.

## Notes

Replayed 140 TypeScript class-role controls (70 sources in both .ts and .tsx) and 37 historical disagreement rows on the exact #448 native binary. Oxc matches all 60 role-control cases the native candidate falsely refuses, but itself refuses 24 that SWC and TypeScript project exactly, and both admit 10 compiler-refused role controls. Do not use a global backend switch or diagnostic exception. Use the original syntax and context to separate admitted AST-role recovery from computed-key refusals. Raw normalized records, compiler class roles and byte ranges are in typescript-contextual-class-admission/scout-v2-448.json.
