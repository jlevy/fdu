---
type: is
id: is-01m8q1wb0gy358w8fc70nxpgrp
title: "Serve types, families, and recent from retained state (A3; #516 Track C)"
kind: task
status: open
priority: 2
version: 16
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: null
labels:
  - performance
dependencies: []
parent_id: is-01m8pvv98qtse81qex61mre9b8
hold: null
hold_until: null
created_at: 2026-11-30T20:20:59.023Z
updated_at: 2026-12-30T15:54:17.187Z
started_at: 2026-11-30T23:08:56.894Z
---
Plan A item 5 (A3) / #516 Track C (Q13). In v0.8.1, PR #501 already retired the write-only ServingIndexes::{recent_files, exact_name_by_directory} structures; semantic_by_directory remains maintained and write-only. Read semantic_by_directory for unfiltered types and families (all, unignored, and ignored=only difference) and implement best-first directory descent over per-directory newest-file maxima for ranked recent (with Q2 demotion count) and explicit newest-first file time sorts. Move work from rows_visited to maintained_index_work; keep the walk as the exact oracle. Gated on fdu-u9mr opened-root ledger jobs.

## Notes

2026-12-30 (#516 Track C): Cleared stale delegate claude-code@vm. Updated title and description because PR #501 in v0.8.1 already retired recent_files and exact_name_by_directory. Remaining scope is reading semantic_by_directory for unfiltered types/families and implementing Q13 best-first descent for recent (bounded by fdu-u9mr benchmarks).
