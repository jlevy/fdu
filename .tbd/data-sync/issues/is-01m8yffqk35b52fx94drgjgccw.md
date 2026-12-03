---
type: is
id: is-01m8yffqk35b52fx94drgjgccw
title: Verify scanner-ready lexer events before framework approval
kind: task
status: open
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies:
  - type: blocks
    target: is-01m8x2g7xndnecanw9j1yazjq7
parent_id: is-01m8x2g7xndnecanw9j1yazjq7
created_at: 2026-12-03T17:33:27.009Z
updated_at: 2026-12-03T17:34:05.603Z
---
Specify which shared lexer events the first Python scanner will consume, including declaration boundaries, logical newlines, indentation and lexical modes. Establish a bounded handoff, source byte offsets and chunk-invariant replay. Committed lexical fragments are a mechanical starting point; show the scanner-facing events can support the initial language fixtures without reconstructing independent string/comment lexing. Keep production entity recognition in fdu-7osi.
