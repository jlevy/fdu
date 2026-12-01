---
type: is
id: is-01m8qqfv6hskc012dyxtdtvkba
title: "PR #232 A5: pin closing the root during a cancellable wait"
kind: task
status: closed
priority: 2
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qqf5af5z0r4ex0tq32vhnk
hold: null
hold_until: null
created_at: 2026-12-01T02:38:38.289Z
updated_at: 2026-12-01T04:00:41.001Z
started_at: 2026-12-01T02:38:53.049Z
closed_at: 2026-12-01T04:00:41.001Z
close_reason: "Fixed in 9c31a196 (PR #232 A5): closing_the_root_ends_a_cancellable_wait_as_closed."
resolution: null
duplicate_of: null
---
Low suggestion. No test closes the root while a changes_cancellable poll waits. Review: https://github.com/jlevy/fdu/pull/232 (review A).
