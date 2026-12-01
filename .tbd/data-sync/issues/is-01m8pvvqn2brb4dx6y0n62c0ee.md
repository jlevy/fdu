---
type: is
id: is-01m8pvvqn2brb4dx6y0n62c0ee
title: Selected Report walks cost 6,400-19,300 instructions per entry
kind: task
status: closed
priority: 2
version: 8
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
delegate: claude-code@vm
labels:
  - performance
dependencies: []
parent_id: is-01m8pvv98qtse81qex61mre9b8
hold: null
hold_until: null
created_at: 2026-11-30T18:35:47.745Z
updated_at: 2026-12-01T01:26:10.833Z
started_at: 2026-11-30T19:19:41.216Z
closed_at: 2026-12-01T01:26:10.833Z
close_reason: "Merged in jlevy/fdu #227 (stack #228), main f7e82cf1, after two independent review rounds."
resolution: null
duplicate_of: null
---
Report projections over an opened root (types, summary+since, recent, tree+include, ignored=exclude) cost 50-160x the ages floor per entry in callgrind. This bead covers the causes #227 changes: RootRead::new re-escapes paths, controls_known_in runs per entry, every entry builds a FileRow and path, every counted file allocates its extension bucket, and recent sorts every file. Two further causes, query_glob::match_tokens allocating per component and the extra passes of ignored=exclude, moved to fdu-uat2 (review A3 on #227). The walks also hold the index read guard for the whole walk (0.8 s at 51k, 6.8 s at 301k for a navigation read); the guard's structural fix is pinned reads (fdu-dmcv). Make the walks cheaper with identical answers and Work.

## Notes

Addressed in efe7489f on claude/metabrowser-up-perf-5-report-walks, draft PR #227, for the causes this description lists; close when #227 merges. Load-independent effect on an opened root's eight-report overview read (perf_probe opened-overview-reports): 1,419,457,683 to 790,486,376 instructions (callgrind, read only) at 21,107 entries; 2,246,548 to 1,123,419 allocations at 51,107 and 13,213,387 to 6,590,258 at 301,107. Wall time is unrecorded: the synthetic-tree timings in #227 are screening only, and the recorded comparison is fdu-u9mr.
