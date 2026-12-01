---
type: is
id: is-01m8r2wr8mmtbk9qp4y1jqg7vy
title: "Graph request and graph view: nodes, containment, in-file edges"
kind: task
status: open
priority: 3
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8qmzzmx32305jyrv2spz2m6
  - type: blocks
    target: is-01m8r2wrrajha410fjv9kvgfj3
  - type: blocks
    target: is-01m8qbdbgeqndxjz34yt7wa2eg
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-12-01T05:57:55.603Z
updated_at: 2026-12-01T15:20:12.940Z
---
Phase 2 of the plan (docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md, sections Graph schema and Graph API and keys). Add GraphRequest in fdu-core (scope, node_kinds, edge_kinds, resolution, languages, entity_depth, fields, metrics, limit_nodes, limit_edges, order), GraphOptions in Python with the same keys, and command-line flags presenting them. Assemble one fdu.graph/1 answer: directory and file nodes from fdu's existing tree rows with their metrics, entity nodes beneath files from the cached structure records, containment by parent, and the in-file relationship edges the scanners resolved. Positional ids in a fixed pre-order, stable keys, one node shape and one edge shape, bounded with exact omitted counts and --limit all for the complete graph, deterministic bytes cached or cold. Add the symbols view. Ship a JSON Schema for fdu.graph/1 in machine-output docs, validate every graph golden against it, test the tree invariants, and cover the Python API in parity. Structure work runs only when structure or a structure view is requested.

## Notes

Testing: tests/golden/cli-structure.tryscript.md over the whole structure-project fixture tree (tallies in list, tree, and languages views; symbols; graph JSON with and without each filter; bounds and omitted counts; cross-file edges per multi-file project; coverage), Python parity over the same requests, and JSON Schema validation of every graph golden.
