---
type: is
id: is-01m8qhcm4cyddkj44mmb3a9yde
title: "PR #220 B1: an ancestor's cover drops a failed descendant without reporting it watched"
kind: bug
status: open
priority: 2
version: 1
labels: []
dependencies: []
parent_id: is-01m8qhckrwxma9cj42zs1q8qhs
created_at: 2026-12-01T00:52:01.292Z
updated_at: 2026-12-01T00:52:01.292Z
---
Medium. crates/fdu-core/src/watch.rs:383, :623-626, :649-650. cover(start) forgets failed entries below start; register reports WatchSetupRace only when path itself was failed, so the scope stays Stale forever. Review: https://github.com/jlevy/fdu/pull/220#issuecomment-7296680741
