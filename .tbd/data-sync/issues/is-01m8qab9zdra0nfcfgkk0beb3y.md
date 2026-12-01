---
type: is
id: is-01m8qab9zdra0nfcfgkk0beb3y
title: "PR #219 A3: every arriving directory is registered a second time on the consumer thread (Medium)"
kind: bug
status: closed
priority: 1
version: 4
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qab8r1cr8y2jxa0zw1nh2s
hold: null
hold_until: null
created_at: 2026-11-30T22:48:58.093Z
updated_at: 2026-12-01T00:13:29.643Z
started_at: 2026-11-30T22:49:06.819Z
closed_at: 2026-12-01T00:13:29.643Z
close_reason: "Fixed in 9cda1e19 (PR #219)"
resolution: null
duplicate_of: null
---
crates/fdu-core/src/watch.rs:406,614-615,745. Review: https://github.com/jlevy/fdu/pull/219#issuecomment-7293998591

## Notes

Fixed in 9cda1e19 (PR #219): creates under recursive watches left to notify, probed for readability only; moved-in and shallow creates still registered; forget is range-based. No speed claim (unmeasured). Tests: a_tree_with_nothing_refused_plans_nothing_and_registers_only_moved_in_directories, a_directory_created_unreadable_is_recorded_and_watched_once_readable.
