---
type: is
id: is-01mam1kbwcra3w2hqs3tw4wzmd
title: "Phase 1.3: Fix Reader/playback bugs, Dark-mode WCAG contrast, docs sync, and CI gate"
kind: bug
status: closed
priority: 1
version: 5
delegate: antigravity-c080debd@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01mam1kc9tn8amn65df28fe557
  - type: blocks
    target: is-01mam1kcqsgq03whnqm32y17d2
parent_id: is-01mam1kac6s4m4d1ra2cba6nwd
hold: null
hold_until: null
review: null
created_at: 2026-12-24T12:49:45.356Z
updated_at: 2026-12-24T17:32:16.487Z
started_at: 2026-12-24T12:49:49.252Z
closed_at: 2026-12-24T17:32:16.487Z
close_reason: "Completed Phase 1 hardening on Draft PR #513 (Stack #508, commit 058aae526): 0 Ruff errors, 0 BasedPyright errors/warnings, 49/49 Node tests, 24/24 Python tests, Linux LC_ALL=C surrogateescape recovery, Dark WCAG contrast, Reader/playback sync, docs sync, and make code-viz-check wired into CI (21/21 green)."
resolution: null
duplicate_of: null
---
Fix B8 (Dark-mode WCAG contrast: --on-accent, --shadow-pinned, .brand-badge, M3 oklchDepthHeat badge text, chronicle playhead pill, --text-meta->--text-sec, :focus-visible, viewport-clamped .hover-panel), H14 (mathlib4 Reader scroll-sync overshoot, initial setLineWindow, L2 FitStrip viewport box & drag scrub), H15 (gzip archive error banner & stop permanent empty cache latch + guarded boot JSON parse), H16 (mathlib4 DOMContentLoaded guard, rAF playback, stopPlay on manual scrub, .is-on toggle), H17 (Esc closes vizdoc-drawer first, dispose tileRibbon on Reader close, tracked leaveTimer in destroy, per-stage hover + zoom/pan hide tooltip + keyboard Enter/Space on thumb), M4 (sync design-principles.md, README.md, vizdoc-architecture.md, active plan spec), B10 (wire make code-viz-check into Makefile & CI).
