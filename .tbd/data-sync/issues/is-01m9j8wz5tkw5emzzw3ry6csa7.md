---
type: is
id: is-01m9j8wz5tkw5emzzw3ry6csa7
title: Prune scanner prototype bloat and build language-extensible structure framework
kind: task
status: closed
priority: 1
version: 7
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: antigravity-69bbc30a@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01m9j8x1b4vrvqpx36m2mtw0j8
  - type: blocks
    target: is-01m9j8x29nkmn89bhaxn94fcvg
  - type: blocks
    target: is-01m9j8x30sr2ae3httcj2m111a
  - type: blocks
    target: is-01m9j8x3t9m2n5prfxvs8bb7k9
parent_id: is-01m9041rzknkemge2y5dqct3e6
hold: null
hold_until: null
review: null
created_at: 2026-12-11T10:03:09.365Z
updated_at: 2026-12-11T11:05:15.198Z
started_at: 2026-12-11T10:03:33.060Z
closed_at: 2026-12-11T11:05:15.198Z
close_reason: Pruned ~92k lines of probe/lexical-scanner/Python-subprocess/exploration bloat and implemented language-extensible StructureExtractor + StructureRegistry + multi-language fdu.graph/1 writer + generic CLI/Python API behind Cargo 'structure' feature.
resolution: null
duplicate_of: null
---
Spec: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md. Delete abandoned hand-rolled lexical scanners, *_probe.rs, source_capture_tests/, Python-hardcoded subprocess worker IPC, explorations/code-structure/, and prototype CI workflows. Add Cargo 'structure' build feature with vetted pure-Rust parsers (oxc_parser 0.159.0, ruff_python_parser 0.0.23, syn 2.0.119) and implement language-extensible StructureExtractor trait, StructureRegistry, unified EntityKind/RelationKind, multi-language fdu.graph/1 writer, generic CLI --extract=graph, and Python PreparedGraph.write_graph.
