---
type: is
id: is-01mam1kd8ekce23h51brcbj85z
title: "Phase 3.1: Decompose vizdoc.js and sibling JS libs into standalone ESM/TypeScript packages"
kind: task
status: open
priority: 2
version: 2
labels: []
dependencies:
  - type: blocks
    target: is-01mam1ke6c0hqse10rd0ytfmw8
parent_id: is-01mam1kac6s4m4d1ra2cba6nwd
created_at: 2026-12-24T12:49:46.765Z
updated_at: 2026-12-24T12:49:47.723Z
---
Split 3,568L vizdoc.js + code_river + tooltip_dock + canvas_motion into strict TypeScript/ESM package with subpath exports, strict .d.ts (H12), eslint/tsc floor fixing 211 braceless statements (H10), budgeted/idle-released CanvasMotion + Metabrowser plugin ResizeObserver/MutationObserver/dispose (H11), esbuild dual ESM/IIFE/plugin output, and self-contained unit tests.
