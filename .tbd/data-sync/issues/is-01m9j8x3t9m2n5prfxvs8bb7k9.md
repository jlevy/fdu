---
type: is
id: is-01m9j8x3t9m2n5prfxvs8bb7k9
title: Implement in-process Lean 4 structure extractor (in-tree scanner)
kind: task
status: open
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies:
  - type: blocks
    target: is-01m9j8x4mg1v3d02z66a7mrnzp
parent_id: is-01m9041rzknkemge2y5dqct3e6
created_at: 2026-12-11T10:03:14.120Z
updated_at: 2026-12-11T10:03:32.502Z
---
Spec: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md. Implement crates/fdu-core/src/structure/extract_lean.rs via StructureExtractor wrapping in-tree lean_declarations.rs. Emit namespaces, structures, inductives, classes, instances, abbrevs/defs/theorems, and written import edges with byte spans and line ranges.
