---
type: is
id: is-01m8q0y3p7c9m7zcxc58xh9n1x
title: A filtered opened report charges every view a full pass
kind: bug
status: closed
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
created_at: 2026-11-30T20:04:28.487Z
updated_at: 2026-12-01T01:26:09.791Z
started_at: 2026-11-30T20:04:37.644Z
closed_at: 2026-12-01T01:26:09.791Z
close_reason: "Merged in jlevy/fdu #224 (stack #228), main f7e82cf1, after two independent review rounds."
resolution: null
duplicate_of: null
---
opened/read.rs report_work charges a filtered report one pass per selection walk plus one full pass over every entry for each view, although every view shapes the one walk's retained result, and adds that prediction to Work.rows_visited, documented as rows examined. A report refused on its prediction reports rows_visited = max_work although it read nothing. At MAX_PAGE_WORK the effective limit is about 333k entries for a filtered files listing and 250k for a tree with extensions. Charge the walk as performed before the read, each view's shaping by the rows it read from the walk's result after it, report rows read, and report 0 for a predicted refusal.

## Notes

Fixed in 8f2b30ca on claude/metabrowser-up-perf-2-report-charge, draft PR #224.
