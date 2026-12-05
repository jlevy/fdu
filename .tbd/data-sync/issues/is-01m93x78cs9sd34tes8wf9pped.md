---
type: is
id: is-01m93x78cs9sd34tes8wf9pped
title: Replay FDU’s Lean declaration observer on the native body corpus
kind: task
status: in_progress
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m9041py4wz2r8j3f43ncngbp
child_order_hints:
  - is-01m93yfdzqxw5096jsyneq39ae
  - is-01m93yfecd3e6df9hbebyhrh36
hold: null
hold_until: null
created_at: 2026-12-05T20:09:41.527Z
updated_at: 2026-12-05T20:31:38.379Z
started_at: 2026-12-05T20:12:49.376Z
---
Compare the existing bounded FDU declaration observer with Lean 4.36.0 parser and .ilean facts for the four hash-pinned Init/Data modules and all 90 direct definition/theorem records. Retain empty observations, exact matches, missing and extra rows, unsupported stops and byte offsets. Verify ordinary metrics remain identical during observation. Use the result to choose a full Lean frontend or bounded extension before changing production admission; neither option is preselected.

## Notes

The exact controlled baseline uses four 29,640-byte Lean 4.36.0 Init/Data modules, verified by Git-source hashes and hosted run 47335940815 artifact 15842161541 (native parser versus .ilean). At FDU 99d0d93e the private body observer emits exactly 0 of 90 reference rows, no extras. It stops at the actual module keyword in every original (offsets 163, 154, 158, 180). Whole-file and 127-byte schedules agree; ordinary code metrics equal EmptySink. Raw retained under lean-body-observer-baseline/observer-parity-baseline.json. Keep this open to register the reproducible observer baseline and compare the native-path design. Do not treat the exact 508-file import replay as declaration evidence.
