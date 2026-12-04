---
type: is
id: is-01m9041phk58x1x33e3jsq9bfd
title: Eliminate supported Lean header omissions on the pinned corpus
kind: task
status: closed
priority: 1
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m9041py4wz2r8j3f43ncngbp
parent_id: is-01m9040fcwfyqxw307b68kye3y
hold: null
hold_until: null
review: null
created_at: 2026-12-04T08:52:01.714Z
updated_at: 2026-12-04T09:23:36.810Z
started_at: 2026-12-04T08:52:06.512Z
closed_at: 2026-12-04T09:23:36.809Z
close_reason: "Hosted strict Lean run 47305149043 on draft #303 head 36a22da5 matches all 2,782 import name and command spans across 508 original files. The native and Rust qualification includes adjacent keyword names. Module bodies and target evidence continue in fdu-p62m."
resolution: null
duplicate_of: null
---
Check import all, public/meta modifier forms and qualified identifier boundaries on original Lean Core files. Match all native facts in the declared header projection before expanding into bodies. Preserve import occurrence vs resolution.

## Notes

Hosted strict header run 47302824521 at draft head ffcb28ef matched 2,782/2,782 name and command spans in all 508 Init/Data files, zero missing or extra. Keep modifier values, target resolution, and module bodies in the later facets. Follow-up adds tests for reserved roots in adjacent qualified names.
