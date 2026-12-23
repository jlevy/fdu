---
type: is
id: is-01maj27zbvc9t43xa7214pd0ns
title: "Phase 1.3: Build Tier 3 virtualized 512px Retina tile mini-ribbon, LOD inspector, and Tier 4 DOM bounds"
kind: feature
status: open
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-12-23-zoomable-retina-document-pyramid.md
labels: []
dependencies:
  - type: blocks
    target: is-01maj28h6at95xk8fqhj2srr2b
parent_id: is-01maj27xzdrn09em282hr2ccmm
created_at: 2026-12-23T18:22:31.802Z
updated_at: 2026-12-23T18:22:50.058Z
---
Implement Tier3TileRibbon inside the Reader left rail (0.15x-0.75x zoom, Fit <-> Ribbon toggle, geometric zoom buckets with instant transform preview, <=16-tile LRU cache, O(log B) line sync with Tier 4), add collapsible LOD & Perf Inspector drawer, and upgrade Tier 4 Markdown (content-visibility: auto + contain-intrinsic-size) and code (TEXT_NODE_MAX_LENGTH=65536 + uniform highlight cap).
