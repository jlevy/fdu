---
type: is
id: is-01mahk52121ytwneex3bwfgcyv
title: Fix hover color-swap bug across all 13 atlas plates (preserve natural hue, scale/darken on hover instead of turning blue)
kind: bug
status: closed
priority: 1
version: 3
delegate: antigravity-c080debd@spud10.local
labels: []
dependencies: []
hold: null
hold_until: null
review: null
created_at: 2026-12-23T13:58:47.585Z
updated_at: 2026-12-23T14:19:50.871Z
started_at: 2026-12-23T13:59:22.716Z
closed_at: 2026-12-23T14:19:50.871Z
close_reason: "Fixed hover color-swap bug across all 13 plates (including Plate 10 Size x Coupling x Churn Terrain): added shared hoverFill() helper preserving exact natural hue while deepening/lifting contrast, scaling larger, and adding same-hue halo + crisp outline. Verified scan.rs stays warm Rust copper on hover ([227,150,99] -> [172,85,28], never accent blue) in Chrome."
resolution: null
duplicate_of: null
---
