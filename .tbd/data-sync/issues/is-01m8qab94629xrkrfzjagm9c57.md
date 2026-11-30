---
type: is
id: is-01m8qab94629xrkrfzjagm9c57
title: "PR #219 A1: a directory that vanishes before its registration aborts WatchPlan::cover (Blocker)"
kind: bug
status: in_progress
priority: 1
version: 2
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qab8r1cr8y2jxa0zw1nh2s
hold: null
hold_until: null
created_at: 2026-11-30T22:48:57.222Z
updated_at: 2026-11-30T22:49:06.123Z
started_at: 2026-11-30T22:49:06.123Z
---
crates/fdu-core/src/watch.rs:253,309-311,328; test double :2180. notify's path-not-found carries no path, so Unregistered::of returns None and cover abandons its stack (siblings unwatched at run time, whole watch fails at start). Review: https://github.com/jlevy/fdu/pull/219#issuecomment-7293998591
