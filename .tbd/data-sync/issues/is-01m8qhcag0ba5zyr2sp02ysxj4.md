---
type: is
id: is-01m8qhcag0ba5zyr2sp02ysxj4
title: "PR #219 B1: cover stops on an unwatch failure from notify 8.2.0's stale descriptors"
kind: bug
status: closed
priority: 0
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qhca4bj4nxv8srpad8e0g1
hold: null
hold_until: null
created_at: 2026-12-01T00:51:51.423Z
updated_at: 2026-12-01T01:56:20.650Z
started_at: 2026-12-01T01:56:18.948Z
closed_at: 2026-12-01T01:56:20.647Z
close_reason: "Fixed in 3f7ef43f (pushed as 3cb3daab) and bb8c6e79 (notify 8.2.1; pushed as b82de661). Disposition: https://github.com/jlevy/fdu/pull/219#issuecomment-7298055294"
resolution: null
duplicate_of: null
---
Blocker. crates/fdu-core/src/watch.rs:377-381 (consequence :608). notify 8.2.0 keeps the descriptor of a deleted watched directory; every later unwatch of an ancestor fails with EINVAL after removing the ancestor's own watch. cover tolerates only WatchNotFound, returns Uncovered::Failed, register escalates once and records nothing, so an arriving directory (rm -rf out; mv in an out holding an unreadable dir) loses even notify's watch: a regression vs base. Fix: ignore unwatch errors in cover; lock notify 8.2.1; real-inotify regression test. Review: https://github.com/jlevy/fdu/pull/219#issuecomment-7296680351
