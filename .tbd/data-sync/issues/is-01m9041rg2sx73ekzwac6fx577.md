---
type: is
id: is-01m9041rg2sx73ekzwac6fx577
title: Verify ordinary-path and graph performance on the exact implementation
kind: task
status: in_progress
priority: 1
version: 13
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m9041rzknkemge2y5dqct3e6
parent_id: is-01m9040fcwfyqxw307b68kye3y
child_order_hints:
  - is-01m90ar591mkgf51hz7f1syx9x
  - is-01m92q45b2jm26yjbt08ra78sm
  - is-01m96j5d11mt9pag5zre99mwdh
  - is-01m96k9x5dzm32acdva894k091
  - is-01m96kaze1bcy8d4tk1zxgnmqq
  - is-01m96rt1bbrfcep74pasffkzs6
  - is-01m96rtje6165cerj7qr8h15y2
  - is-01m96sttf1hverr059an7seqsj
hold: null
hold_until: null
created_at: 2026-12-04T08:52:03.712Z
updated_at: 2026-12-09T00:12:26.596Z
started_at: 2026-12-06T19:35:05.262Z
---
Replay paired noninferiority for ordinary metadata, code and words, measure cold/warm structure and streaming export at scale, and verify platform, memory, cache and artifact compatibility on the exact candidate.

## Notes

2026-12-08: Performance and stabilization layers #478 (graph/worker), #481 (Lean CRLF index), #482 (scanner/cache/query), and #483-#487 (refusals, bounded multi-root reports, cache identity, npm policy, serde_json 1.0.157) are stacked through #487 (27/27 CI green). Quiet-host controlled paired benchmarks remain open.
