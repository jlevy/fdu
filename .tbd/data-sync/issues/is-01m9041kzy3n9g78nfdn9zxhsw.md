---
type: is
id: is-01m9041kzy3n9g78nfdn9zxhsw
title: Define and enforce exact scanner qualification
kind: task
status: closed
priority: 1
version: 6
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m9041mekpr7n2p5sqs8sj2pv
  - type: blocks
    target: is-01m9041qd5hacb3pvp0b90mxr7
parent_id: is-01m9040fcwfyqxw307b68kye3y
hold: null
hold_until: null
review: null
created_at: 2026-12-04T08:51:59.101Z
updated_at: 2026-12-04T09:42:34.619Z
started_at: 2026-12-04T08:52:06.498Z
closed_at: 2026-12-04T09:42:34.614Z
close_reason: "Plan and qualification controls require complete predeclared evidence and exact counts. Draft #303 head deb59d9b passes all 21 standard CI jobs and both native runs; remaining production oracle cells and export parity continue in fdu-b1k1 and fdu-23kl."
resolution: null
duplicate_of: null
---
Replace permissive measured thresholds. Register supported dialect, entity, attribute and edge scope before measuring. Reject any known miss and any stopped or unavailable required corpus cell. Add fail-closed qualification controls.

## Notes

Draft #303 changes the release contract to exact integer counts, a complete predeclared scope, and strict whole-source switches for Python, JS/TS, and Lean. Portable qualification tests pass. Production evidence collection and final gate integration continue in fdu-b1k1 and fdu-23kl.
