---
type: is
id: is-01m8prekzpx0ynf1xx9d3z3mkk
title: A reconciled observation gap stays in tree status forever
kind: bug
status: closed
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8preh7828b7k7bfbe4bac01
hold: null
hold_until: null
created_at: 2026-11-30T17:36:12.278Z
updated_at: 2026-11-30T20:23:28.348Z
started_at: 2026-11-30T18:02:39.253Z
closed_at: 2026-11-30T19:50:06.323Z
close_reason: "Fixed in f86b4f36 (draft PR #220, stack #221)."
resolution: null
duplicate_of: null
---
Every directory created under observation retains an observation_gap issue (WatchSetupRace), and drop_disproven_issues exempts gaps, so the issue outlives the relist that closed it and the directory itself. fdu --watch then repaints errors a cold run of the same tree does not report, which breaks the four-outcome rule (tree status includes errors), and routine gaps fill the 64-issue bound and push real permission issues into the omitted count. Retire a gap when a reconciliation that covers its path and began after it completes; the journal keeps each Invalidated change.

## Notes

Fixed in f86b4f36 on claude/metabrowser-up-3-reconciled-gaps, draft PR #220 (stack #221).
