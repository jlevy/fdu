---
type: is
id: is-01m8q1vbwbw5kegr98jb2gra2d
title: "Spike: read Lean .ilean files for declarations, references, and imports"
kind: task
status: open
priority: 4
version: 1
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
labels:
  - lean
dependencies: []
parent_id: is-01m8q1v1b1rfe7xawc79a4w5xp
created_at: 2026-11-30T20:20:27.145Z
updated_at: 2026-11-30T20:20:27.145Z
---
Lean's .ilean (JSON, format version 6) holds a module's direct imports, declaration ranges, and every reference tagged with its enclosing declaration; Mathlib's cache ships them, so lake exe cache get provides a reference graph without elaboration. Prototype an optional reader that joins them to fdu's file rows, gated on the format version and keyed by Lake's .ilean.hash. Batch, opt-in, outside the default path.
