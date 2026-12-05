---
type: is
id: is-01m93x78cs9sd34tes8wf9pped
title: Replay FDU’s Lean declaration observer on the native body corpus
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m9041py4wz2r8j3f43ncngbp
hold: null
hold_until: null
created_at: 2026-12-05T20:09:41.527Z
updated_at: 2026-12-05T20:12:49.377Z
started_at: 2026-12-05T20:12:49.376Z
---
Compare the existing bounded FDU declaration observer with Lean 4.36.0 parser and .ilean facts for the four hash-pinned Init/Data modules and all 90 direct definition/theorem records. Retain empty observations, exact matches, missing and extra rows, unsupported stops and byte offsets. Verify ordinary metrics remain identical during observation. Use the result to choose a full Lean frontend or bounded extension before changing production admission; neither option is preselected.
