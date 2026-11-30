---
type: is
id: is-01m8q1v7jbt6r79yba4eytvbcy
title: Separate documentation-comment lines in code counts
kind: task
status: open
priority: 3
version: 1
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
labels:
  - lean
dependencies: []
parent_id: is-01m8q1v1b1rfe7xawc79a4w5xp
created_at: 2026-11-30T20:20:22.729Z
updated_at: 2026-11-30T20:20:22.729Z
---
Optional doc_comment_lines metric beside comment_lines for languages with a lexical doc-comment form: Lean /-- and /-!, Rust /// and //!, JSDoc /** */; Python docstrings need the structure tier. Measures documentation coverage without a parser. Decide whether it belongs in code-sloc or the structure analyzer; it must not change code_lines.
