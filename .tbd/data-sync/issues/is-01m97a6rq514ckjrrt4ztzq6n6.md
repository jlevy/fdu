---
type: is
id: is-01m97a6rq514ckjrrt4ztzq6n6
title: "Phase 1 spike: fdu extraction fixture and 5-view graph visualization workbench"
kind: task
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-12-06-fdu-code-graph-visualization.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m97a6pz1xx4jhe411shm3q5r
hold: null
hold_until: null
review: null
created_at: 2026-12-07T03:54:20.248Z
updated_at: 2026-12-07T04:29:50.747Z
started_at: 2026-12-07T03:57:56.460Z
closed_at: 2026-12-07T04:29:50.747Z
close_reason: "Phase 1 spike complete: built zero-dep 5-view fdu.graph/1 static HTML workbench (215.8 KiB raw / 48.8 KiB gzipped template) over pinned Slice M (crates/) and Slice L (full repo) extractions; verified with Node unit tests and headless Chrome CDP (0 console/CSP/network errors); updated plan spec with reusable Rust CLI HTML builder design and Metabrowser SDK 0.8 alignment."
resolution: null
duplicate_of: null
---
Produce pinned Slice M (crates/) and Slice L (full repo) fdu.graph/1 fixtures from the fdu repository, implement the shared CodeGraphModel projection IR, and build the 5-view side-by-side workbench under explorations/graph-viz/ to run the 6-task evaluation rubric.
