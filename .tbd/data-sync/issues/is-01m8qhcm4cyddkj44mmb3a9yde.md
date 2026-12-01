---
type: is
id: is-01m8qhcm4cyddkj44mmb3a9yde
title: "PR #220 B1: an ancestor's cover drops a failed descendant without reporting it watched"
kind: bug
status: closed
priority: 2
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qhckrwxma9cj42zs1q8qhs
hold: null
hold_until: null
created_at: 2026-12-01T00:52:01.292Z
updated_at: 2026-12-01T02:28:54.684Z
started_at: 2026-12-01T02:28:51.731Z
closed_at: 2026-12-01T02:28:54.684Z
close_reason: "Fixed in 43c0ae32: success is reported when any failure lies at or below the directory (WatchPlan::failed_within). Test a_failed_directory_registered_with_its_ancestor_is_reported_watched. https://github.com/jlevy/fdu/pull/220#issuecomment-7298655200"
resolution: null
duplicate_of: null
---
Medium. crates/fdu-core/src/watch.rs:383, :623-626, :649-650. cover(start) forgets failed entries below start; register reports WatchSetupRace only when path itself was failed, so the scope stays Stale forever. Review: https://github.com/jlevy/fdu/pull/220#issuecomment-7296680741
