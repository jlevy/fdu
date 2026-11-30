---
type: is
id: is-01m8qansjh55re4xefwh68gwgg
title: "PR #223 A7: drifted statements: largest structure, 4450be7's crates, A6 state and duplicate beads (Low)"
kind: bug
status: closed
priority: 3
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qan6bs7g5b5n6xhaghr22m
hold: null
hold_until: null
created_at: 2026-11-30T22:54:41.745Z
updated_at: 2026-11-30T23:21:21.431Z
started_at: 2026-11-30T22:54:45.943Z
closed_at: 2026-11-30T23:21:21.431Z
close_reason: "Fixed in 452aabe: wording corrected (largest serving structure; 4450be7 differs only in pytest configuration); A6 cites fdu-5d6e (8ef2db2d) and A5 fdu-xp09 (a20034c3); duplicates fdu-g24h and fdu-z5ko closed."
resolution: null
duplicate_of: null
---
Low. Plan 1 line 30 (the arena slots, not the recency order, are the largest structure: say largest serving structure); line 104 (4450be7's crates differ from main's only in pytest configuration); lines 463 and 494 (A6 has 8ef2db2d on claude/fdu-memory-1-arena-fit citing fdu-5d6e, while the plan cites fdu-g24h: two beads for one item). Fix: correct the wording, update A6's state, merge the duplicate beads. PR #223, review https://github.com/jlevy/fdu/pull/223#issuecomment-7294021912
