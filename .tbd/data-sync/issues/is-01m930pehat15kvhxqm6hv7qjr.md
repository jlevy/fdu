---
type: is
id: is-01m930pehat15kvhxqm6hv7qjr
title: Match TypeScript class roles across await and yield line breaks
kind: bug
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m92shd48w6j2pdy5z5pkpzbx
created_at: 2026-12-05T11:51:10.633Z
updated_at: 2026-12-05T11:51:10.633Z
---
Independent TypeScript 5.9.3 AST controls distinguish computed member keys, ordinary method returns, async methods, generators and static blocks at await/yield line breaks. Some are syntactic refusals; others use a class declaration where a same-line operand is a class expression. Require original spans and roles in both directions, and include LF, CRLF, U+2028/U+2029, comment trivia and TS/TSX. The retained 468-case replay has eight older disagreements. Evaluate frontend AST recovery before changing diagnostic filters because admission alone can still emit the wrong class role.
