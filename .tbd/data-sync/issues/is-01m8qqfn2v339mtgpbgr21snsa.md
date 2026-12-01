---
type: is
id: is-01m8qqfn2v339mtgpbgr21snsa
title: "PR #231 A1: 'Every operation is bounded' says more than the table supports"
kind: bug
status: closed
priority: 2
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qqf4tdt51f031x48gp7b6h
hold: null
hold_until: null
created_at: 2026-12-01T02:38:32.026Z
updated_at: 2026-12-01T04:00:38.883Z
started_at: 2026-12-01T02:38:49.548Z
closed_at: 2026-12-01T04:00:38.883Z
close_reason: "Fixed in e540c02c (PR #231 A1): bounds sentence narrowed in OpenedIndex docs and README. Reply: https://github.com/jlevy/fdu/pull/231#issuecomment-7300271222"
resolution: null
duplicate_of: null
---
Low. opened.rs:203 and fdu-py README.md:439. Discovery and refresh of a directory are not bounded by a constant. Review: https://github.com/jlevy/fdu/pull/231 (review A).
