---
type: is
id: is-01m8r2wr8mmtbk9qp4y1jqg7vy
title: "Graph view and symbols preset: nodes, containment, in-file edges"
kind: task
status: open
priority: 3
version: 8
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
updated_at: 2026-12-01T23:55:45.109Z
---
Layer 9 of the plan (docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md, sections The Graph View, Bounds and Defaults, and Requesting the Graph).

- Request: ViewSpec::Graph in the existing Query, Selection, and ViewSpec model, with no second request type. Selection gains entity kinds in --kind (each family filtered only when the list names one of its kinds) and three new values: --edges LIST|none, --resolution (a set of resolved, ambiguous, external, unresolved), and --entity-depth. Amend the principles' axis table. The selection applies to every view's tallies (one query, one answer). graph implies the structure unit, as content views imply their analysis.
- Answer: a section in fdu.report's reports array with the full envelope (request, status, provenance, analysis, roots). Directory and file nodes are the tree view's rows (kind, sizes, complete, entry_ignored, ignored, times, classification, metrics) plus id and parent; entity nodes beneath files from the cached structure records; containment by parent; the in-file relationship edges. Ids in pre-order with siblings in the section's sort order; stable keys; one node shape and one edge shape; target_omitted on an edge whose target a bound or the selection left out.
- Bounds: best-first expansion by the sort metric (a node is eligible once its parent is kept); defaults of 4,000 nodes and 4,000 edges, confirmed or changed by measuring edges per kept node on the tier 3 corpora; --limit N sets both and --limit all lifts them; depth, share, breadth, and entity depth unbounded by default; omissions as tree rows carry them, plus entity counts.
- Formats: JSON and YAML; JSON Lines one line per section; text as an outline with an edge-count note; paths and long refuse the view by name.
- Presets: symbols = graph --edges none, restricted to entity nodes before the bound. full leaves out graph, symbols, and imports.
- No graph pages: paged reads at an opened root belong to fdu-77wc.
- Bump the report schema; document the section in docs/machine-output.md with a JSON Schema; Python constructs its values from the same answer.

## Notes

Testing: tests/golden/cli-structure.tryscript.md over the whole structure-project fixture tree (tallies in list, tree, and languages views; symbols; graph JSON with and without each selection: --kind, --edges, --resolution, --entity-depth, --include; bounds, omissions, and omitted counts; the text outline; coverage), Python parity over the same requests, and softschema validate --schema of every graph golden against the section's JSON Schema. Cross-file edges join the goldens with fdu-qkpq.
