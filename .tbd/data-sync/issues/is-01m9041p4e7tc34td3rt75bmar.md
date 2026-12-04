---
type: is
id: is-01m9041p4e7tc34td3rt75bmar
title: Qualify Rust structure and relationships beyond the exact name baseline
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
created_at: 2026-12-04T08:52:01.293Z
updated_at: 2026-12-04T09:20:41.368Z
started_at: 2026-12-04T09:20:33.940Z
---
Retain 5,195 function-name matches and add full kinds, signatures, parentage, attributes and edge occurrences and targets. Use pinned Rust, FDU and eza sources with appropriate independent comparisons.

## Notes

The pinned native census covers 149 original files. All 5,195 Rust FN nodes expose parameter ranges. 5,098 have bodies and 97 are semicolon declarations. Nearest syntax owners classify 2,985 functions and 2,210 methods, with 31 nested functions owned by another function. The next replay compares full item, name, parameter, body-or-semicolon ranges and owner anchors. Existing FDU coverage proves names only.
