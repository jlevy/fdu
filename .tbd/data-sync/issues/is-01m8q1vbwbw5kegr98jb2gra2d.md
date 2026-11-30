---
type: is
id: is-01m8q1vbwbw5kegr98jb2gra2d
title: "Spike: read Lean .ilean files for declarations, references, and imports"
kind: task
status: open
priority: 3
version: 5
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
labels:
  - lean
dependencies:
  - type: blocks
    target: is-01m8qbdg4t3baejwn1a0g76sem
  - type: blocks
    target: is-01m8qbdbgeqndxjz34yt7wa2eg
parent_id: is-01m8q1v1b1rfe7xawc79a4w5xp
created_at: 2026-11-30T20:20:27.145Z
updated_at: 2026-11-30T23:09:25.701Z
---
Lean's .ilean (JSON, format version 6: version, module, directImports, references, decls) holds a module's direct imports, declaration ranges, and every reference tagged with its enclosing declaration; Mathlib's cache ships them, so lake exe cache get provides a reference graph without elaboration. First measure Mathlib's total .ilean size and reference count. Join by module name through the Lake source directories, not by path. .ilean has no declaration kinds or docstrings: get kinds by joining fdu's lexical declarations (fdu-labw) to .ilean declaration ranges by line, not from doc-gen4's database, which needs a full build. Gate on the format version and report an unknown version as unavailable. The files sit under .lake/, which is ignored, so an --ignored=exclude scan prunes them; read them as an explicit input. Decide whether fdu hand-writes a bounded JSON reader, as it did for TOML, or takes a dependency. Batch, opt-in, outside the default path. Feeds the plan (fdu-zhcm) before the structure schema is fixed (PR #229 review A15).
