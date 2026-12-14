---
type: is
id: is-01m9j8x3t9m2n5prfxvs8bb7k9
title: Implement in-process Lean 4 structure extractor (in-tree scanner)
kind: task
status: closed
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: antigravity-69bbc30a@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01m9j8x4mg1v3d02z66a7mrnzp
parent_id: is-01m9041rzknkemge2y5dqct3e6
hold: null
hold_until: null
review: null
created_at: 2026-12-11T10:03:14.120Z
updated_at: 2026-12-11T11:05:17.269Z
started_at: 2026-12-11T10:50:39.476Z
closed_at: 2026-12-11T11:05:17.269Z
close_reason: Implemented crates/fdu-core/src/structure/structure_lean.rs pure-Rust zero-dep Lean 4 scanner; all 10 unit tests passing.
resolution: null
duplicate_of: null
---
Spec: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md. Implement crates/fdu-core/src/structure/extract_lean.rs via StructureExtractor wrapping in-tree lean_declarations.rs. Emit namespaces, structures, inductives, classes, instances, abbrevs/defs/theorems, and written import edges with byte spans and line ranges.
