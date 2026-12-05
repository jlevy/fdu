---
type: is
id: is-01m9041py4wz2r8j3f43ncngbp
title: Reach exact Lean declarations, scope and relationships beyond headers
kind: task
status: in_progress
priority: 1
version: 13
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m9041r0c2sceknnwdtjg9fr7
parent_id: is-01m9040fcwfyqxw307b68kye3y
child_order_hints:
  - is-01m93x78cs9sd34tes8wf9pped
  - is-01m93xxwwsgzn3ar9bc65wktae
  - is-01m93zmt3jg6f8ew77j39spqk5
  - is-01m93zmtfghkxdhbv6djehnzfa
  - is-01m93zmtvjayx1xtz4w5crx304
  - is-01m940yjbey6a7w67a1y0brcz2
  - is-01m943smh272d01n1xq1ggn5m4
hold: null
hold_until: null
created_at: 2026-12-04T08:52:02.115Z
updated_at: 2026-12-05T22:04:35.233Z
started_at: 2026-12-04T12:17:17.549Z
---
Exercise Lean Core and a pinned Mathlib corpus with native syntax, .ilean and labelled kinds. Check source-declared scope, decl spans, attributes, attachment and edge targets; measure generated exclusions explicitly.

## Notes

Lean 4.36.0 header qualification is separately exact for all 2,782 imports in 508 Init/Data files (fdu-cz6w). Four original Init/Data modules contain 48 direct definitions and 42 direct theorems with exact Lean syntax versus .ilean name spans. Exact FDU baseline on the same four sources observes 0 of 90 names with zero extras because all four private declaration replays stop explicitly at the module header. See fdu-y74c and lean-body-observer-baseline/observer-parity-baseline.json. Full body extraction, context/attributes/relationships, external source-module syntax extensions and Mathlib remain open. Qualify the opt-in native parser route alongside the bounded observer before production integration.
