---
type: is
id: is-01m8qqfssrvd7t4nddqsds2y22
title: "PR #232 A4: second Python cancel test cannot detect a cancel that disturbs other waiters"
kind: bug
status: closed
priority: 2
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qqf5af5z0r4ex0tq32vhnk
hold: null
hold_until: null
created_at: 2026-12-01T02:38:36.856Z
updated_at: 2026-12-01T04:00:40.620Z
started_at: 2026-12-01T02:38:52.197Z
closed_at: 2026-12-01T04:00:40.620Z
close_reason: "Fixed in 9c31a196 (PR #232 A4): Python test cancels a waiting poll beside another."
resolution: null
duplicate_of: null
---
Low. test_opened_changes_cancel.py:71-80. Review: https://github.com/jlevy/fdu/pull/232 (review A).
