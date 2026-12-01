---
type: is
id: is-01m8qqfj512mzbcenpa2krny8m
title: "PR #230 A2: test does not pin the tree's level-step comparison"
kind: bug
status: in_progress
priority: 2
version: 2
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qqf47h7r79p3ekvdf0ahdg
hold: null
hold_until: null
created_at: 2026-12-01T02:38:29.025Z
updated_at: 2026-12-01T02:38:48.206Z
started_at: 2026-12-01T02:38:48.206Z
---
Low. opened.rs:4221 a_projection_whose_work_meets_its_budget_exactly_is_complete seeds one level; opened/read.rs:723 level-step > to >= goes unnoticed. Review: https://github.com/jlevy/fdu/pull/230 (review A).
