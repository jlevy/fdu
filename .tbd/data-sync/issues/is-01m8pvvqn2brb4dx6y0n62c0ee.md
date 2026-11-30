---
type: is
id: is-01m8pvvqn2brb4dx6y0n62c0ee
title: Selected Report walks cost 6,400-19,300 instructions per entry
kind: task
status: in_progress
priority: 2
version: 6
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
delegate: claude-code@vm
labels:
  - performance
dependencies: []
parent_id: is-01m8pvv98qtse81qex61mre9b8
hold: null
hold_until: null
created_at: 2026-11-30T18:35:47.745Z
updated_at: 2026-11-30T20:28:01.088Z
started_at: 2026-11-30T19:19:41.216Z
---
Report projections over an opened root (types, summary+since, recent, tree+include, ignored=exclude) cost 50-160x the ages floor per entry in callgrind: RootRead::new re-escapes paths, controls_known_in runs per entry, recent sorts every file, query_glob::match_components allocates, ignored=exclude adds passes. They also hold the index read guard for the whole walk (0.8 s at 51k, 6.8 s at 301k for a navigation read). Make the walks cheaper with identical answers and Work; leave the guard's structural fix to a design decision.

## Notes

Fixed in efe7489f on claude/metabrowser-up-perf-5-report-walks, draft PR #227. Guard-held overview read: 731 to 440 ms at 51k, 5.9 to 3.5 s at 301k; the guard itself is addressed by pinned reads (fdu-dmcv).
