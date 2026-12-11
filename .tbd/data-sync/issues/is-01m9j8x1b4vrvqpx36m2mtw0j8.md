---
type: is
id: is-01m9j8x1b4vrvqpx36m2mtw0j8
title: Implement in-process Python structure extractor (ruff_python_parser)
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
created_at: 2026-12-11T10:03:11.582Z
updated_at: 2026-12-11T10:03:31.392Z
---
Spec: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md. Implement crates/fdu-core/src/structure/extract_python.rs via StructureExtractor using ruff_python_parser 0.0.23. Emit classes, functions, methods, constructors (__init__), type aliases, constants, imports, and base-class inheritance edges with exact byte spans, line ranges, modifiers, and lexical parents.
