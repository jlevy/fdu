---
type: is
id: is-01majfda60c6b87p2qw1mbx42d
title: "Graph extraction peak memory is up to 2.7x v0.8.0's: bound it without losing the speed"
kind: bug
status: open
priority: 1
version: 2
labels:
  - performance
dependencies: []
parent_id: is-01mah6pkjhjrpks61d78xfdtrg
created_at: 2026-12-23T22:12:38.208Z
updated_at: 2026-12-24T00:10:33.388Z
---
Parallel extractor from PR #499. fdu-source: 43.7 to 109.9 MiB on Linux, 48.7 to 131.8 on macOS (exp-241). Find where the memory goes (allocator reset policy, per-worker arenas, window of finished results) and bound it.

## Notes

Bounded in 9a3ec43b and 1a1a9623, on PR #506; awaiting review and the maintainer's decision on what remains above v0.8.0.
