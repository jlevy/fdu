---
type: is
id: is-01m9j8x1b4vrvqpx36m2mtw0j8
title: Implement in-process Python structure extractor (ruff_python_parser)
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
created_at: 2026-12-11T10:03:11.582Z
updated_at: 2026-12-11T11:05:15.900Z
started_at: 2026-12-11T10:50:37.517Z
closed_at: 2026-12-11T11:05:15.900Z
close_reason: Implemented crates/fdu-core/src/structure/structure_python.rs using ruff_python_parser 0.0.23; all unit tests passing.
resolution: null
duplicate_of: null
---
Spec: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md. Implement crates/fdu-core/src/structure/extract_python.rs via StructureExtractor using ruff_python_parser 0.0.23. Emit classes, functions, methods, constructors (__init__), type aliases, constants, imports, and base-class inheritance edges with exact byte spans, line ranges, modifiers, and lexical parents.
