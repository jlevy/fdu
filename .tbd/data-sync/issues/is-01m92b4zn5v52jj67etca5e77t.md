---
type: is
id: is-01m92b4zn5v52jj67etca5e77t
title: Verify the inherited macOS ticker gate on the SWC draft
kind: bug
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m91ydxdd1h8hxz7jkyfmk717
hold: null
hold_until: null
created_at: 2026-12-05T05:34:38.243Z
updated_at: 2026-12-05T05:34:48.088Z
started_at: 2026-12-05T05:34:48.087Z
---
Review A1 on #416. macOS CI failed when the progress test saw no frame in five runs. The isolated retry at the unchanged 480d2e4f head passed; native corpus and the remaining gates all passed.
