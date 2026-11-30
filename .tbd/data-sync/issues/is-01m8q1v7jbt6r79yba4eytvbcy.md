---
type: is
id: is-01m8q1v7jbt6r79yba4eytvbcy
title: Separate documentation-comment lines in code counts
kind: task
status: open
priority: 3
version: 2
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
labels:
  - structure
dependencies: []
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-11-30T20:20:22.729Z
updated_at: 2026-11-30T23:09:17.285Z
---
Optional doc_comment_lines metric beside comment_lines for languages with a lexical doc-comment form: Lean /-- and /-!, Rust /// and //!, JSDoc /** */; Python docstrings need the structure tier. Measures documentation coverage without a parser. Decide whether it belongs in code-sloc or the structure analyzer; it must not change code_lines.
