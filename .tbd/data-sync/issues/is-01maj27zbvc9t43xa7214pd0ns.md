---
type: is
id: is-01maj27zbvc9t43xa7214pd0ns
title: "Phase 1.3: Build VizDoc L3 TileRibbon, LOD inspector, and L4 DomReader bounds"
kind: feature
status: in_progress
priority: 1
version: 5
spec_path: docs/project/specs/active/plan-2026-12-23-vizdoc-multiscale-document-rendering.md
delegate: antigravity-c080debd@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01maj28h6at95xk8fqhj2srr2b
parent_id: is-01maj27xzdrn09em282hr2ccmm
hold: null
hold_until: null
created_at: 2026-12-23T18:22:31.802Z
updated_at: 2026-12-23T20:11:06.320Z
started_at: 2026-12-23T20:11:06.319Z
---
Implement TileRibbon inside the Reader left rail (0.15x-0.75x zoom, FitStrip <-> TileRibbon toggle, geometric ZoomBuckets with instant transform preview, <=16-tile TileCache, O(log B) LineWindow sync with DomReader), add collapsible VizDoc LOD & Perf Inspector drawer, and upgrade DomReader Markdown (content-visibility: auto DomSections) and code (TEXT_NODE_MAX_LENGTH=65536 TextChunks + uniform highlight cap).
