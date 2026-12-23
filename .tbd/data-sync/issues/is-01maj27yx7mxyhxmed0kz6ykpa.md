---
type: is
id: is-01maj27yx7mxyhxmed0kz6ykpa
title: "Phase 1.2: Wire Tier 1 mip-cached contact-sheet atlas and Tier 2 fit ribbon"
kind: feature
status: open
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-12-23-zoomable-retina-document-pyramid.md
labels: []
dependencies:
  - type: blocks
    target: is-01maj27zbvc9t43xa7214pd0ns
parent_id: is-01maj27xzdrn09em282hr2ccmm
created_at: 2026-12-23T18:22:31.334Z
updated_at: 2026-12-23T18:22:31.802Z
---
Implement Tier1AtlasCache (shared GPU atlas pages, geometric mip steps, <=6ms idle rasterization slices, <=64 MiB VRAM cap) wired into Plate 02 blueprint_wall, and Tier2FitRibbon backing drawLongThumbnail in anchored tooltips and Reader overview mode.
