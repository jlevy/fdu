---
type: is
id: is-01m8q1v1b1rfe7xawc79a4w5xp
title: "Lean 4 support: classification, code lines, and source-declared structure"
kind: epic
status: open
priority: 2
version: 7
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
labels:
  - lean
  - code-analysis
dependencies: []
child_order_hints:
  - is-01m8q1v33z02v4k2y3qqtq70mr
  - is-01m8q1v5c844cje1hj43tn1rbx
  - is-01m8q1v7jbt6r79yba4eytvbcy
  - is-01m8q1v9mm7d15kzg61f3rfs1s
  - is-01m8q1vbwbw5kegr98jb2gra2d
  - is-01m8t22mkbawymcxwx1yj9ekbr
created_at: 2026-11-30T20:20:16.347Z
updated_at: 2026-12-02T00:22:08.742Z
---
fdu does not recognize .lean files as of 0.6.0, so Mathlib-scale Lean repositories show as unknown types with no code lines. Add Lean end to end, mirroring Metabrowser's Lean support (its plan-2026-11-25-lean-language-support: linguist's Lean family and color #3d6ac9, extensions .lean and .hlean, lakefile.lean as Lean, lean-toolchain not Lean). Order: classify, count code lines with fixtures, then source-declared declarations and doc comments, then optionally consume Lean's own .ilean outputs. Rationale: the Lean sections of docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md.
