---
type: is
id: is-01m8prekzpx0ynf1xx9d3z3mkk
title: A reconciled observation gap stays in tree status forever
kind: bug
status: open
priority: 2
version: 1
labels: []
dependencies: []
parent_id: is-01m8preh7828b7k7bfbe4bac01
created_at: 2026-11-30T17:36:12.278Z
updated_at: 2026-11-30T17:36:12.278Z
---
Every directory created under observation retains an observation_gap issue (WatchSetupRace), and drop_disproven_issues exempts gaps, so the issue outlives the relist that closed it and the directory itself. fdu --watch then repaints errors a cold run of the same tree does not report, which breaks the four-outcome rule (tree status includes errors), and routine gaps fill the 64-issue bound and push real permission issues into the omitted count. Retire a gap when a reconciliation that covers its path and began after it completes; the journal keeps each Invalidated change.
