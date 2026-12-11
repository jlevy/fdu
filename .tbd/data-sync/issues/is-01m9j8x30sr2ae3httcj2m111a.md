---
type: is
id: is-01m9j8x30sr2ae3httcj2m111a
title: Implement in-process Rust structure extractor (syn)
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
created_at: 2026-12-11T10:03:13.304Z
updated_at: 2026-12-11T10:03:32.148Z
---
Spec: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md. Implement crates/fdu-core/src/structure/extract_rust.rs via StructureExtractor using syn 2.0.119 + proc-macro2 span-locations. Emit modules, structs, enums, unions, traits, type aliases, impl blocks, functions, methods, constants/statics, and written use import edges.
