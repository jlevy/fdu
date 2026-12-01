---
type: is
id: is-01m8qzw5fs3bvfbhxcgmn8vtnr
title: "PR #233 F1: no test fails without the announce_reconcile newer-mark guard"
kind: bug
status: in_progress
priority: 2
version: 2
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qzv9jasvpp1cmd2btgtsqg
hold: null
hold_until: null
created_at: 2026-12-01T05:05:10.649Z
updated_at: 2026-12-01T05:05:16.810Z
started_at: 2026-12-01T05:05:16.810Z
---
Medium. crates/fdu-core/src/index.rs:3979-3981; disabling the guard leaves the lib suite green. Add index-level tests: a lost hint, and a newer pass announcing first. Review: https://github.com/jlevy/fdu/pull/233#issuecomment-7300807189
