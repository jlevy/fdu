---
type: is
id: is-01m8qans2dnby4dw6ba89gfm1a
title: "PR #223 A6: U11, U10, and the columnar accessor rest only on the old integration (Medium)"
kind: bug
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qan6bs7g5b5n6xhaghr22m
hold: null
hold_until: null
created_at: 2026-11-30T22:54:41.229Z
updated_at: 2026-11-30T23:21:20.766Z
started_at: 2026-11-30T22:54:45.941Z
closed_at: 2026-11-30T23:21:20.766Z
close_reason: "Fixed in 452aabe: U11 and the columnar accessor moved to plan 1's 'Awaiting a Second Caller or a Measurement', U10 to plan 2's 'Awaiting a Second Caller', each with the condition that brings it back (Q14, Q18)."
resolution: null
duplicate_of: null
---
Medium. Plan 1 lines 288-293 and 334-345; plan 2 lines 95 and 356-368 at ed367083. No fdu surface sends several differently selected reports in one read; U10 has one consumer; the columnar accessor's motivation is a host materializing a 50,000-row catalog per read. Fix: move them under a heading that states the condition that brings each back (a second caller, or an fdu surface that needs it). PR #223, review https://github.com/jlevy/fdu/pull/223#issuecomment-7294021912
