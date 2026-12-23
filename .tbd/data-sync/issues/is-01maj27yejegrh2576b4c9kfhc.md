---
type: is
id: is-01maj27yejegrh2576b4c9kfhc
title: "Phase 1.1: Build Document Display List IR, physical-pixel LOD model, and VRAM budget (doc_pyramid.js)"
kind: feature
status: open
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-12-23-zoomable-retina-document-pyramid.md
labels: []
dependencies:
  - type: blocks
    target: is-01maj27yx7mxyhxmed0kz6ykpa
parent_id: is-01maj27xzdrn09em282hr2ccmm
created_at: 2026-12-23T18:22:30.865Z
updated_at: 2026-12-23T18:22:31.334Z
---
Create explorations/code-viz-atlas/doc_pyramid.js with buildDocumentIR (Markdown, code, data; monotonic [l0, l1] blocks + Float32Array lineIndex), PhysicalLodModel (physPx = cssFontPx * zoom * dpr, smooth cross-fade ramp, presets), calibrated O(1) clipMicro, font-batched Canvas2D helpers, and PyramidBudget LRU accounting with zero-sized canvas eviction.
