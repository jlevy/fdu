---
type: is
id: is-01m9j8x30sr2ae3httcj2m111a
title: Implement in-process Rust structure extractor (syn)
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
created_at: 2026-12-11T10:03:13.304Z
updated_at: 2026-12-11T11:05:16.808Z
started_at: 2026-12-11T10:50:38.892Z
closed_at: 2026-12-11T11:05:16.808Z
close_reason: Implemented crates/fdu-core/src/structure/structure_rust.rs using syn 2.0.119 + proc-macro2 span-locations; all unit tests passing.
resolution: null
duplicate_of: null
---
Spec: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md. Implement crates/fdu-core/src/structure/extract_rust.rs via StructureExtractor using syn 2.0.119 + proc-macro2 span-locations. Emit modules, structs, enums, unions, traits, type aliases, impl blocks, functions, methods, constants/statics, and written use import edges.
