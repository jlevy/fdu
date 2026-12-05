---
type: is
id: is-01m9041p4e7tc34td3rt75bmar
title: Qualify Rust structure and relationships beyond the exact name baseline
kind: task
status: in_progress
priority: 1
version: 9
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m9041r0c2sceknnwdtjg9fr7
parent_id: is-01m9040fcwfyqxw307b68kye3y
child_order_hints:
  - is-01m90ehpp89az0s7j3k1x40z6x
  - is-01m90h3cznwzpy91nbjdpmf1kx
  - is-01m90j2t1nwcqwae5mdr5hk49m
  - is-01m93v505j8wwssf333jpv9f4g
hold: null
hold_until: null
created_at: 2026-12-04T08:52:01.293Z
updated_at: 2026-12-05T19:33:30.416Z
started_at: 2026-12-04T09:20:33.940Z
---
Retain 5,195 function-name matches and add full kinds, signatures, parentage, attributes and edge occurrences and targets. Use pinned Rust, FDU and eza sources with appropriate independent comparisons.

## Notes

Draft #304 at 5d5e5e2d establishes the native denominator: 5,195 complete function items over 149 files, with named byte spans matching the retained original scanner receipt, 2,210 methods, 2,985 other functions, 5,098 bodies and 97 semicolon declarations. All 33 controls pass; compare FDU scanner records and qualify remaining kinds and edges before closing.
