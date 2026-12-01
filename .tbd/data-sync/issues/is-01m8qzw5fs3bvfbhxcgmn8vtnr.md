---
type: is
id: is-01m8qzw5fs3bvfbhxcgmn8vtnr
title: "PR #233 F1: no test fails without the announce_reconcile newer-mark guard"
kind: bug
status: closed
priority: 2
version: 4
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qzv9jasvpp1cmd2btgtsqg
hold: null
hold_until: null
created_at: 2026-12-01T05:05:10.649Z
updated_at: 2026-12-01T16:53:04.626Z
started_at: 2026-12-01T05:05:16.810Z
closed_at: 2026-12-01T16:53:04.626Z
close_reason: "Fixed in 19573375 (PR #233); review G mutations M1-M4 confirm; CI 46685901565 green."
resolution: null
duplicate_of: null
---
Medium. crates/fdu-core/src/index.rs:3979-3981; disabling the guard leaves the lib suite green. Add index-level tests: a lost hint, and a newer pass announcing first. Review: https://github.com/jlevy/fdu/pull/233#issuecomment-7300807189

## Notes

Fixed locally in 19573375 on claude/fdu-up-e4-quiet-refresh (two index-level tests; both fail with the guard disabled). Head cbfb599d (also carries the clippy 1.100 assert_is_empty fix). NOT PUSHED; close after push and reply.
