---
type: is
id: is-01m9041py4wz2r8j3f43ncngbp
title: Reach exact Lean declarations, scope and relationships beyond headers
kind: task
status: in_progress
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m9041r0c2sceknnwdtjg9fr7
parent_id: is-01m9040fcwfyqxw307b68kye3y
hold: null
hold_until: null
created_at: 2026-12-04T08:52:02.115Z
updated_at: 2026-12-04T12:24:19.075Z
started_at: 2026-12-04T12:17:17.549Z
---
Exercise Lean Core and a pinned Mathlib corpus with native syntax, .ilean and labelled kinds. Check source-declared scope, decl spans, attributes, attachment and edge targets; measure generated exclusions explicitly.

## Notes

The #316 c835a6e1 hosted Lean 4.36.0 receipt (run 47332241574) agrees on all 2,782 import names, complete command spans and written flags across 508 original Init/Data files. It has zero missing, extra or flag disagreements, and positive witnesses for public, meta and all. Independent Astra review is posted. Body declarations, namespace scope, attributes and relationship targets remain open here. The next slice uses original explicit def/theorem names and their written scopes with retained pinned compiler metadata plus hosted syntax evidence. Broader Lean and Mathlib still need qualification.
