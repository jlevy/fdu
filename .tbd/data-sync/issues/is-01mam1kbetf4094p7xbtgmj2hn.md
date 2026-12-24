---
type: is
id: is-01mam1kbetf4094p7xbtgmj2hn
title: "Phase 1.2: Fix VizDoc, CodeRiver, TooltipDock, and CanvasMotion core JS blockers"
kind: bug
status: closed
priority: 1
version: 4
delegate: antigravity-c080debd@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01mam1kc9tn8amn65df28fe557
parent_id: is-01mam1kac6s4m4d1ra2cba6nwd
hold: null
hold_until: null
review: null
created_at: 2026-12-24T12:49:44.921Z
updated_at: 2026-12-24T17:32:16.474Z
started_at: 2026-12-24T12:49:48.879Z
closed_at: 2026-12-24T17:32:16.474Z
close_reason: "Completed Phase 1 hardening on Draft PR #513 (Stack #508, commit 058aae526): 0 Ruff errors, 0 BasedPyright errors/warnings, 49/49 Node tests, 24/24 Python tests, Linux LC_ALL=C surrogateescape recovery, Dark WCAG contrast, Reader/playback sync, docs sync, and make code-viz-check wired into CI (21/21 green)."
resolution: null
duplicate_of: null
---
Fix B5 (CardAtlas frameBudgetMs:0 & failed rasterSlot infinite rAF loops), B6 (CodeRiver CSS color allowlist + structured hit data), H6 (LodPolicy NaN validation, sketchPhysPx<=textPhysPx, live hash), H7 (renderFitStrip/TileCache full cache keys + hashed themeKey + standalone budget + null getContext), H8 (vizdoc empty file, findBlockRangeForY out-of-range, 4-backtick fences, multi-line HTML comments, H5/H6, unclosed mermaid, CR normalization), H9 (TooltipDock near-corner bowtie quad + falsy-zero timestamp), M1-M5 (mountTileRibbon setDoc(null)/hover dedupe/dispose, createTileCache render-before-evict/Set LRU/dispose, CanvasMotion null ctx/save-restore/bisection Bezier/buffer zeroing test, CodeRiver ragged/NaN/fitText, CJS global pollution guard) + regression tests.
