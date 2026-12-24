---
type: is
id: is-01mam1kc9tn8amn65df28fe557
title: "Phase 2.1: Extract shared Canvas primitives, OKLCH hover/contrast, and structured TooltipSpec"
kind: task
status: open
priority: 2
version: 3
labels: []
dependencies:
  - type: blocks
    target: is-01mam1kd8ekce23h51brcbj85z
  - type: blocks
    target: is-01mam1kdr1h175zend79n8nncr
parent_id: is-01mam1kac6s4m4d1ra2cba6nwd
created_at: 2026-12-24T12:49:45.785Z
updated_at: 2026-12-24T12:49:47.264Z
---
Eliminate 4-11x helper duplication across all 6 *_views_*.js files, break atlas_views_a <-> atlas_views_c cycle (B7), retire innerHTML tooltips for structured TooltipSpec (B6 full), replace remaining 292 hardcoded hex color lines + dark kindColors/catColors (B8 full), fix identity-hue hover violations & promote hovered marks in 5 dense plates (H18), fix silent truncation caps & bidirectional coupling bugs (M1-M4).
