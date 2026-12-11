---
type: is
id: is-01m9j8x29nkmn89bhaxn94fcvg
title: Implement in-process JS/JSX/TS/TSX structure extractor (oxc_parser)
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
created_at: 2026-12-11T10:03:12.564Z
updated_at: 2026-12-11T10:03:31.780Z
---
Spec: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md. Implement crates/fdu-core/src/structure/extract_js_ts.rs via StructureExtractor using oxc_parser 0.159.0 covering JavaScript, JSX, TypeScript, and TSX (.js/.mjs/.cjs/.jsx/.ts/.mts/.cts/.tsx). Emit namespaces, classes, interfaces, enums, type aliases, functions, methods, constructors, fields, constants, imports, extends, and implements edges.
