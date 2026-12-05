---
type: is
id: is-01m929ed1ebbdx54f0td4h94vf
title: Prepare graph inventory keys and a bounded walk over explicit capture
kind: task
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels:
  - structure
dependencies: []
parent_id: is-01m8x2dmek62mj5pkmafe1yxtb
hold: null
hold_until: null
created_at: 2026-12-05T05:04:49.709Z
updated_at: 2026-12-05T05:05:29.200Z
started_at: 2026-12-05T05:05:29.198Z
---
Use the same retained PreparedCapture and lossless report path encoding for graph file and directory identity. Establish canonical root keys independent of argument order, preserve root position on report joins, and walk the immutable inventory without a recursive call stack or a second copied tree. Preserve exact metadata across mutations during reads, and explicitly test other filesystem entry kinds, non-UTF-8 names, and short-circuiting output. This is a production graph-inventory foundation; wire publication and language producers follow in separate layers.
