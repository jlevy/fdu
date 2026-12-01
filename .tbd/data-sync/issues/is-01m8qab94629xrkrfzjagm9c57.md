---
type: is
id: is-01m8qab94629xrkrfzjagm9c57
title: "PR #219 A1: a directory that vanishes before its registration aborts WatchPlan::cover (Blocker)"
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
created_at: 2026-11-30T22:48:57.222Z
updated_at: 2026-12-01T00:13:28.877Z
started_at: 2026-11-30T22:49:06.123Z
closed_at: 2026-12-01T00:13:28.876Z
close_reason: "Fixed in 9cda1e19 (PR #219); reply https://github.com/jlevy/fdu/pull/219#issuecomment-7296075979"
resolution: null
duplicate_of: null
---
crates/fdu-core/src/watch.rs:253,309-311,328; test double :2180. notify's path-not-found carries no path, so Unregistered::of returns None and cover abandons its stack (siblings unwatched at run time, whole watch fails at start). Review: https://github.com/jlevy/fdu/pull/219#issuecomment-7293998591

## Notes

Fixed in 9cda1e19 (PR #219): cover passes over a vanished directory; path-less not-found placed by whether the directory exists; WalkingBackend fails as notify does. Tests: a_directory_gone_before_its_registration_is_passed_over, the_real_backend_passes_over_a_directory_gone_before_its_registration.
