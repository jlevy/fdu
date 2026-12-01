---
type: is
id: is-01m8qny2dshedy38f4j6pxv0rp
title: Reports get their own documented work maximum once reads walk a pin (Q10)
kind: task
status: open
priority: 3
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
labels: []
dependencies: []
parent_id: is-01m8pvv98qtse81qex61mre9b8
created_at: 2026-12-01T02:11:27.289Z
updated_at: 2026-12-01T02:11:27.289Z
---
Decided 2026-12-01 as Q10 (as recommended) in the query-semantics plan's Decisions (Both Plans); ledger gap G28. MAX_PAGE_WORK bounds a page's rows and GIL hold, and a report's walk under the index lock; once pinned reports (fdu-p7q1) take the walk off the lock, the second reason is gone, and a filtered report over about a million entries still cannot be answered. Keep MAX_PAGE_WORK for pages, and give reports their own documented maximum, re-derived from what it then protects (a latency the caller chooses). A3 (fdu-6wo3) charges unfiltered views their maintained reads. Starts after fdu-p7q1 lands.
