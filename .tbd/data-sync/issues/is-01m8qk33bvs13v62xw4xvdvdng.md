---
type: is
id: is-01m8qk33bvs13v62xw4xvdvdng
title: "Opened report: count the volumes capacity pass at the version it ran, not the read's"
kind: task
status: open
priority: 3
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
labels: []
dependencies: []
parent_id: is-01m8pvv98qtse81qex61mre9b8
created_at: 2026-12-01T01:21:46.363Z
updated_at: 2026-12-01T01:21:46.363Z
---
Review D1 on jlevy/fdu#224 (comment 7297398275). observe_report_capacity runs its pass under its own short guard before the read; the read then counts that pass (capacity_pass, and volumes_passes for an answered report) from the index as the read sees it. If commits land between the two, the count is off by the entries added or removed, and a report that fit at the pass but no longer fits at the read is refused on its prediction with rows_visited 0 although the pass ran (contradicting read.rs:252 and fdu-engine-architecture.md). Mostly pre-existing (answered charge always counted this way; zero-row refusal since 8f2b30ca). max_work is never exceeded. Fix: carry the pass's own row count with VolumesObservation and use it in both charges; or document that the pass is counted at the read's version. Also pin review D4: tests for a one-filesystem root and a mixed request with several reports.
