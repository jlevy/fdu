---
type: is
id: is-01m8pvvkpcmv72xkkja1m60byf
title: Flat and aggregate reads build rows before testing the selection
kind: task
status: in_progress
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
delegate: claude-code@vm
labels:
  - performance
dependencies: []
parent_id: is-01m8pvv98qtse81qex61mre9b8
hold: null
hold_until: null
created_at: 2026-11-30T18:35:43.692Z
updated_at: 2026-11-30T20:27:39.915Z
started_at: 2026-11-30T18:35:53.894Z
---
opened/read.rs flat_projection and aggregate_projection built every visited entry's whole row (path_of, a re-escaped portable path, classify_name) before EntrySelection::admits, which reads only the portable key, kind, attrs and ignored. Admit from the key and retained facts first, then build rows only for admitted entries, reusing the iterated key as the row's portable path. Rows and Work counters stay identical.

## Notes

Fixed in 4e5ccc0d on claude/metabrowser-up-perf-1-select-first, draft PR #222 (bottom of the perf stack, based on #218).
