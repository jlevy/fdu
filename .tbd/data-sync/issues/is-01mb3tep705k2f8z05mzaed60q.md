---
type: is
id: is-01mb3tep705k2f8z05mzaed60q
title: Honor --ignored and selection Filter on --extract=graph, prepare_capture, and prepare_graph (#516 B.1)
kind: feature
status: open
priority: 1
version: 1
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels:
  - structure
dependencies: []
parent_id: is-01mb3te8a43jges9pka9xg3wae
created_at: 2026-12-30T15:52:42.972Z
updated_at: 2026-12-30T15:52:42.972Z
---
GitHub #516 B.1. In v0.8.1, crates/fdu/src/cli/cli_graph_extraction.rs rejects --ignored and all selection flags, Python prepare_graph() has no ignored/filter parameter, and GraphInventory::visit() walks every retained entry unconditionally, parsing .venv/, node_modules/, target/, and dist/ and burning extraction caps. Wire unified Filter into GraphExportOptions (with_filter), GraphInventory::visit_filtered (pruning excluded subtrees before source reads/parsing), CLI ALLOWED flags, and Python prepare_graph()/write_graph(). Record active filter in fdu.graph/1 header inventory.scope while staying byte-identical under default Filter::default().
