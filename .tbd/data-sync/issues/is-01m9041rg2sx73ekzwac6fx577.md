---
type: is
id: is-01m9041rg2sx73ekzwac6fx577
title: Verify ordinary-path and graph performance on the exact implementation
kind: task
status: in_progress
priority: 1
version: 12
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
updated_at: 2026-12-06T23:08:11.608Z
started_at: 2026-12-06T19:35:05.262Z
---
Replay paired noninferiority for ordinary metadata, code and words, measure cold/warm structure and streaming export at scale, and verify platform, memory, cache and artifact compatibility on the exact candidate.

## Notes

2026-12-06. Registered updated correctness-qualified workload boundaries through #465 for all five languages, preserving existing +3% ordinary gate and separating parser/projection, compiler admission, resource scope, batch graph and edit/warm scenarios. E/scanner-performance-registration/qualified-workloads-through-465.md SHA 091799cd7eb607c211b76fcde1f8276e3af2e071bf5b479dcfbaacec2647f01f. Controlled timings have not run while active exact build/QA passes occupy the host.
