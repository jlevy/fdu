---
type: is
id: is-01m8q1wyagwa7ftndg509bbx9n
title: Fit a detached index's arena at build return
kind: task
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
delegate: claude-code@vm
labels:
  - performance
  - memory
dependencies: []
parent_id: is-01m8pvv98qtse81qex61mre9b8
hold: null
hold_until: null
created_at: 2026-11-30T20:21:18.800Z
updated_at: 2026-11-30T22:56:13.243Z
started_at: 2026-11-30T22:56:10.003Z
closed_at: 2026-11-30T22:56:13.243Z
close_reason: "Duplicate of fdu-5d6e (in progress, 8ef2db2d on claude/fdu-memory-1-arena-fit), which fits the arena wherever bulk construction ends: a walk, opened discovery, and a snapshot load. Merged per review A7 on #223; the core plan's A6 now cites fdu-5d6e."
resolution: duplicate
duplicate_of: is-01m8q2mgzahs06ntch32y9g0p6
---
Plan A item 5 (A6). Shrink the arena to its length plus bounded headroom when a detached build returns (capacity was 524,288 slots for 301,105 entries: 101 B/entry). For opened roots the pinned-reads plan's L1 chunked arena subsumes this. Verified by the live-heap probe and a capacity assertion; no behavior change. Work started on claude/fdu-memory-1-arena-fit.
