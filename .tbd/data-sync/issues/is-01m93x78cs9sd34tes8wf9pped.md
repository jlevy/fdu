---
type: is
id: is-01m93x78cs9sd34tes8wf9pped
title: Replay FDU’s Lean declaration observer on the native body corpus
kind: task
status: in_progress
priority: 2
version: 6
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
updated_at: 2026-12-05T20:32:31.172Z
started_at: 2026-12-05T20:12:49.376Z
---
Compare the existing bounded FDU declaration observer with Lean 4.36.0 parser and .ilean facts for the four hash-pinned Init/Data modules and all 90 direct definition/theorem records. Retain empty observations, exact matches, missing and extra rows, unsupported stops and byte offsets. Verify ordinary metrics remain identical during observation. Use the result to choose a full Lean frontend or bounded extension before changing production admission; neither option is preselected.

## Notes

Draft #453 42bd2136 is formally linked above #452, with distinct Lean native run 47564748547 and artifact 15951856554 verifying the native report, exact FDU observer names and stops from the raw log. The existing observer remains 0 of 90 across 4 originals; strict qualification refuses it. Independent review exposed order and provenance mistakes in the comparison, fixed in local follow-up b97e70c5 with committed reversed-order and file/report/binary drift tests. Strict incomplete replay retains results, and ordinary metrics are identical to the empty sink across two schedules. Keep open for exact updated review and CI. A separate opt-in native candidate is fdu-73vj.
