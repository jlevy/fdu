---
type: is
id: is-01m8q1v9mm7d15kzg61f3rfs1s
title: Lexical Lean declaration and doc-comment extractor
kind: task
status: open
priority: 3
version: 2
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
labels:
  - lean
dependencies: []
parent_id: is-01m8q1v1b1rfe7xawc79a4w5xp
created_at: 2026-11-30T20:20:24.851Z
updated_at: 2026-11-30T20:25:25.862Z
---
Extend the streaming lexer into a source-declared Lean extractor: declarations (def, theorem, lemma, abbrev, instance, structure, class, inductive, axiom, opaque, example) after optional @[...] attributes and modifiers, the namespace and section stack, module syntax (module, public import, public meta section), adjacent /-- doc comments and /-! module docs. Label results source-declared: to_additive, simps, deriving, and macros generate declarations it cannot see. Validate recall against doc-gen4's api-docs.db or .ilean decls on Mathlib. Emits through the structure analyzer's tables (fdu-7osi); serves Metabrowser's proposed Lean Docs view.
