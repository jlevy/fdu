---
type: is
id: is-01mb3tep705k2f8z05mzaed60q
title: Honor --ignored and selection Filter on --extract=graph, prepare_capture, and prepare_graph (#516 B.1)
kind: feature
status: in_progress
priority: 1
version: 8
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: antigravity-7b791e1d@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01mb4jd5t9fh2v5bvy05gyja0e
  - type: blocks
    target: is-01mb4jd7jgffgxa4q5vp7qh57n
  - type: blocks
    target: is-01mb3teqn624ph973vqwt5fxg1
  - type: blocks
    target: is-01mb3terkre1q5k66zt319xz38
parent_id: is-01mb3te8a43jges9pka9xg3wae
hold: null
hold_until: null
created_at: 2026-12-30T15:52:42.972Z
updated_at: 2026-12-31T15:34:29.992Z
started_at: 2026-12-31T11:03:08.846Z
---
GitHub #516 B.1. In v0.8.1, crates/fdu/src/cli/cli_graph_extraction.rs rejects --ignored and all selection flags, Python prepare_graph() has no ignored/filter parameter, and GraphInventory::visit() walks every retained entry unconditionally, parsing .venv/, node_modules/, target/, and dist/ and burning extraction caps. Wire unified Filter into GraphExportOptions (with_filter), GraphInventory::visit_filtered (pruning excluded subtrees before source reads/parsing), CLI ALLOWED flags, and Python prepare_graph()/write_graph(). Record active filter in fdu.graph/1 header inventory.scope while staying byte-identical under default Filter::default().

## Notes

2026-12-30 (#516 B.1; PR #519 Review A, A14, A15, A16, A18): Bind Filter once before capture/analysis; push eligible restrictions into capture via Scope.population and Request::validate before analyzers run; narrow-only export filters (reject widening/contradictory options). Negotiate versioned wire contract (fdu.graph/2) for filtered/enriched exports while keeping unfiltered fdu.graph/1 unchanged for old readers. Align canonical root-relative portable identity with one-shot file rows and manifest report_position/snapshot joins; specify complete-envelope stream validation (header + summary + exit).

2026-12-31 (Stack #521 Layer 5): Implemented on branch feat/roadmap-5-graph-filter-and-cli, PR #525, commit 19b3129ae. Passed local make check + make cross-lint (all 5 targets); awaiting PR #525 CI and merge before closing.
