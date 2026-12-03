---
type: is
id: is-01m8r2wr8mmtbk9qp4y1jqg7vy
title: "Graph view and symbols preset: nodes, containment, in-file edges"
kind: task
status: open
priority: 3
version: 17
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: null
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
updated_at: 2026-12-03T03:28:20.179Z
started_at: 2026-12-03T03:22:58.168Z
---
Implement layer 9 from the code-structure scanner plan. Use The Graph View, Bounds and Defaults, Selection Axes, and the layer 9 delivery checklist as the source of truth. The graph shares Q16 node admission and has separate edge and text budgets. Entry kinds and entity kinds are separate axes.

Build the symbols list section, the bounded graph projection and the staged, opt-in graph preset. Exercise omitted targets, kept containers, coverage and the format-equivalence tests described in the plan. Apply the release process wire-schema rubric when publishing the shape.

## Notes

Testing: tests/golden/cli-structure.tryscript.md over the whole structure-project fixture tree (tallies in list, tree, and languages views; symbols; graph JSON without structure and with it, with and without each selection: --kind with its admitted: false containers, --edges, --resolution, --entity-depth, --include; bounds, omissions, and omitted counts; the text and --format tree outline; per-row structure coverage and the analyzer's accuracy), Python parity over the same requests, and schema validation of every graph golden. Invariants: one null-parent node per root; admitted: false nodes have an admitted descendant; with bounds lifted, admitted entity nodes per kind equal the tally for complete, reliably measured records. A truncated fixture asserts an exact tally larger than the retained nodes. Capped and unreliable fixtures assert the reported lower-bound or trusted-context outcomes. Cross-file edges join the goldens with fdu-qkpq.
