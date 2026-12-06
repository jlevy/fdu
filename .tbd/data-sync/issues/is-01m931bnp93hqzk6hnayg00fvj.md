---
type: is
id: is-01m931bnp93hqzk6hnayg00fvj
title: Match the TypeScript JSX lexer’s empty-argument trivia
kind: bug
status: in_progress
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m92shd48w6j2pdy5z5pkpzbx
hold: null
hold_until: null
created_at: 2026-12-05T12:02:46.089Z
updated_at: 2026-12-06T19:35:11.613Z
started_at: 2026-12-05T12:09:15.434Z
---
Nine independent TSX follow-up rows isolate one pre-existing over-refusal: TypeScript 5.9.3 admits U+200B within empty JSX type arguments, while both #442 before and after A1 refuse. Qualify exact compiler lexer trivia without widening other JSX escapes or changing prior output modes. Keep relative byte spans, scanner errors and adjacent line-comment regressions visible.

## Notes

An independent 116-source replay tested 29 code points in JSX arguments, ordinary code, computed string keys and comments. The only two projection mismatches are U+200B in the empty JSX arguments and ordinary token trivia. U+200B inside a string key or comment already preserves written bytes. The pinned TypeScript lexer classifies that point as whitespace; solve through token-aware handling or a backend that supports it, never a blind source substitution.

Independent empty JSX attribute review additionally reproduces U+200B inside an attribute and a child expression, with Unicode-prefix controls. Both old and new native profiles refuse, while TypeScript 5.9.3 syntactic admission succeeds. The same mismatch occurs in ordinary lexical trivia. Keep the empty-attribute witness narrow and address U+200B as lexer trivia. E/review-empty-jsx-attributes/minimized.json.

Deep design review found no supported complete typed trivia seam in pinned SWC 0.7.0. Preferred native direction is an explicit TypeScript-profile whitespace mode. A test-only alternative resolves original TypeScript syntax, protects token content, and certifies scanner gaps before any equal-width adaptation. Preserve JSX text via pos..end because getStart can skip leading U+200B. 23 original sources across three native routes and 31 source-classification cases provide evidence. No bytes changed in the prototype. Keep full corpus, runtime and performance gates open. E/astra-u200b-design/design.md SHA b9912898b60f6ddd65b01928ec9c475c8f14b3357843d41171139d501c7b299b.
