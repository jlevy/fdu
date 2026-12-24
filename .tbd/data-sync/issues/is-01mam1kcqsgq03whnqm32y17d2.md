---
type: is
id: is-01mam1kcqsgq03whnqm32y17d2
title: "Phase 2.2: Split atlas.css and unify atlas_app.js + mathlib4_app.js into shared app shell"
kind: task
status: open
priority: 2
version: 2
labels: []
dependencies:
  - type: blocks
    target: is-01mam1kd8ekce23h51brcbj85z
parent_id: is-01mam1kac6s4m4d1ra2cba6nwd
created_at: 2026-12-24T12:49:46.232Z
updated_at: 2026-12-24T12:49:46.765Z
---
Split atlas.css into tokens.css + atlas-shell.css + reader-shell.css and retire MATHLIB_EXTRA_CSS; extract shared theme-palette, archive-loader, stateful code-highlighter, ResizeObserver stage-controller, tooltip-controller, reader-shell, and atlas-shell (H13, H17), collapsing ~1,400 duplicated lines into thin dataset adapters.
