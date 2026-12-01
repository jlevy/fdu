---
type: is
id: is-01m8qabh7qsvhgcfrcyvv5hs56
title: Register directories created during lost inotify events in recursively watched subtrees
kind: bug
status: open
priority: 2
version: 2
labels: []
dependencies: []
parent_id: is-01m8qab8r1cr8y2jxa0zw1nh2s
created_at: 2026-11-30T22:49:05.527Z
updated_at: 2026-12-01T00:05:19.491Z
---
PR #219 review A5 (pre-existing): https://github.com/jlevy/fdu/pull/219#issuecomment-7293998591

After an inotify overflow (or any escalation), notify registers nothing new: it adds watches only on IN_CREATE/IN_MOVED_TO with IN_ISDIR, and those events are the ones lost. NativeWatch::maintain (crates/fdu-core/src/watch.rs) syncs only the plan's shallow directories after an escalation, so a directory created anywhere else during the lost window is read by the reconciliation but stays unwatched: later changes inside it produce no event, silently.

Possible fix: have the escalation's reconciliation hand back the directories it newly listed (or the watch layer list the escalated scope for directories notify does not watch) so they can be registered and relisted. Needs a way to know which directories notify already watches, or an idempotent IN_MASK_ADD re-registration whose cost is measured per docs/project/guides/performance-loop.md before it ships.

## Notes

Deferred from PR #219 review A5. Waits on a way to register directories an escalation's reconciliation newly lists, with measured cost.
