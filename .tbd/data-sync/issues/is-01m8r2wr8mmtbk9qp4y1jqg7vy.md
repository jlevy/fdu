---
type: is
id: is-01m8r2wr8mmtbk9qp4y1jqg7vy
title: "Graph view and symbols preset: nodes, containment, in-file edges"
kind: task
status: in_progress
priority: 3
version: 14
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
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
hold: null
hold_until: null
created_at: 2026-12-01T05:57:55.603Z
updated_at: 2026-12-03T03:25:53.394Z
started_at: 2026-12-03T03:22:58.168Z
---
Layer 9 of the plan (docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md, sections The Graph View, Coverage and Accuracy, Bounds and Defaults, and Requesting the Graph).

- Request: ViewSpec::Graph in the existing Query, Selection, and ViewSpec model, with no second request type. Use --kind for entry admission and --entity-kind for entity admission. Add --edges, --resolution, and --entity-depth following the shared axis table. Amend the principles' axis table. The selection applies to every view's tallies (one query, one answer).
- Analysis: graph implies nothing, since it has a metadata meaning (principles, "Cost flows one way"). Without structure in the request's analysis it holds directory and file nodes only, heaviest first, no edges, and a note naming --analyze=structure; no file is read. symbols and imports imply structure.
- Answer: a section in fdu.report's reports array with the full envelope (request, status, provenance, analysis, roots). Directory and file nodes are the tree view's rows (kind, sizes, complete, entry_ignored, ignored, times, classification, metrics, per-row coverage) plus id and parent; entity nodes beneath files from the cached structure records; containment by parent; in-file relationship edges. A node the selection rejected but kept as a container carries admitted: false. Ids in pre-order with siblings in the section's sort order; stable keys; one node shape and one edge shape; target_omitted on an edge whose target a bound or the selection left out.
- Before fdu-qkpq: pending edges are left out, counted in omitted as pending_edges, and named in a note, so no carried edge changes meaning when the link pass lands.
- Bounds: best-first expansion (a node is eligible once its parent is kept), keeping the first eligible node in the sort key's own direction: largest first for size and metric sorts, newest first for time, name order for name. --reverse reverses only sibling order, never survival. Defaults of 4,000 nodes and 4,000 edges, confirmed or changed by measuring edges per kept node on the tier 3 corpora; Use the shared Q16 node budget and a separate edge budget. --limit retains its row meaning. Entry depth, breadth and minimum share follow the tree. Entity depth bounds nesting below the file. Retain exact omissions and entity counts.
- Formats: JSON and YAML; JSON Lines one line per section; text and --format tree as an outline with an edge-count note; paths and long refuse the view by name.
- Presets: symbols = graph --edges none with structure implied, restricted to entity nodes before the bound. full leaves out graph, symbols, and imports.
- No graph pages: paged reads at an opened root belong to fdu-77wc.
- Apply the release process wire-schema rubric. Document the section in docs/machine-output.md with a JSON Schema. Python constructs its values from the same answer.
- Schema validation: softschema 0.6.0 (the benchmark environment's dev pin) validates only frontmatter documents. Raise the pin to a release with the pure-yaml profile (review C ran 0.9.1: softschema validate --profile pure-yaml --contract fdu:Report/<n> --status enforced --schema S report.json); softschema is first-party, so the cool-off does not apply.

## Notes

Testing: tests/golden/cli-structure.tryscript.md over the whole structure-project fixture tree (tallies in list, tree, and languages views; symbols; graph JSON without structure and with it, with and without each selection: --kind with its admitted: false containers, --edges, --resolution, --entity-depth, --include; bounds, omissions, and omitted counts; the text and --format tree outline; per-row structure coverage and the analyzer's accuracy), Python parity over the same requests, and schema validation of every graph golden. Invariants: one null-parent node per root; admitted: false nodes have an admitted descendant; with bounds lifted, admitted entity nodes per kind equal the tally except in capped files, where a capped fixture asserts the difference. Cross-file edges join the goldens with fdu-qkpq.
