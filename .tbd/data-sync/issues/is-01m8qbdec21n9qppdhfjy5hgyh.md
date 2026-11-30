---
type: is
id: is-01m8qbdec21n9qppdhfjy5hgyh
title: Additive structure counts per file
kind: task
status: open
priority: 3
version: 1
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
labels:
  - structure
dependencies: []
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-11-30T23:07:36.694Z
updated_at: 2026-11-30T23:07:36.694Z
---
PR #229 review A22. A rung before symbol tables: per-file additive counts (definitions by kind, documented definitions) in the METRICS registry, which fit fixed-size content records, roll up and partition like code lines, and give treemaps and the languages view functions, types, and documentation coverage. fdu-a51g (doc-comment lines) is the first. State per language what a lexical count misses (TypeScript arrow functions, macro-generated Rust items, Lean attribute-generated declarations) and label counts source-declared.
