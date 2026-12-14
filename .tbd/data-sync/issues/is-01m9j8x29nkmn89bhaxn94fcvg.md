---
type: is
id: is-01m9j8x29nkmn89bhaxn94fcvg
title: Implement in-process JS/JSX/TS/TSX structure extractor (oxc_parser)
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
created_at: 2026-12-11T10:03:12.564Z
updated_at: 2026-12-11T11:05:16.401Z
started_at: 2026-12-11T10:50:38.299Z
closed_at: 2026-12-11T11:05:16.401Z
close_reason: Implemented crates/fdu-core/src/structure/structure_js_ts.rs using oxc_parser 0.159.0 across JS/JSX/TS/TSX; all unit tests passing.
resolution: null
duplicate_of: null
---
Spec: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md. Implement crates/fdu-core/src/structure/extract_js_ts.rs via StructureExtractor using oxc_parser 0.159.0 covering JavaScript, JSX, TypeScript, and TSX (.js/.mjs/.cjs/.jsx/.ts/.mts/.cts/.tsx). Emit namespaces, classes, interfaces, enums, type aliases, functions, methods, constructors, fields, constants, imports, extends, and implements edges.
