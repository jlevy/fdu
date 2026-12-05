---
type: is
id: is-01m9041py4wz2r8j3f43ncngbp
title: Reach exact Lean declarations, scope and relationships beyond headers
kind: task
status: in_progress
priority: 1
version: 6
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
hold: null
hold_until: null
created_at: 2026-12-04T08:52:02.115Z
updated_at: 2026-12-05T20:09:41.527Z
started_at: 2026-12-04T12:17:17.549Z
---
Exercise Lean Core and a pinned Mathlib corpus with native syntax, .ilean and labelled kinds. Check source-declared scope, decl spans, attributes, attachment and edge targets; measure generated exclusions explicitly.

## Notes

The #316 hosted Lean 4.36.0 receipt (run 47332241574) agrees on all 2,782 import names, complete command spans and written flags across 508 original Init/Data files. It has zero missing, extra or flag disagreements, and positive witnesses for public, meta and all.

The first declaration cohort in #319 at fc1ab6f8 replays four complete Init/Data modules (29,640 bytes). Hosted Lean syntax and the independently retained package compiler artifact agree on all 48 direct definition and 42 direct theorem names, their original spans and the selected namespace witnesses (run 47335940815). Astra verified the cohort denominator and refusal cases. This is a native reference check with distinct artifact paths through Lean's frontend. FDU's production body extraction, unmeasured declaration and name forms, attributes, relationships and Mathlib remain open.
