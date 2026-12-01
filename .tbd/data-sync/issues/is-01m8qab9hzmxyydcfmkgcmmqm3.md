---
type: is
id: is-01m8qab9hzmxyydcfmkgcmmqm3
title: "PR #219 A2: with relist_new_dirs false, a directory created in a shallow directory is never relisted (Medium)"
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
created_at: 2026-11-30T22:48:57.663Z
updated_at: 2026-12-01T00:13:29.271Z
started_at: 2026-11-30T22:49:06.489Z
closed_at: 2026-12-01T00:13:29.270Z
close_reason: "Fixed in 9cda1e19 (PR #219)"
resolution: null
duplicate_of: null
---
crates/fdu-core/src/watch.rs:231,406,456-458,495,1649. Review: https://github.com/jlevy/fdu/pull/219#issuecomment-7293998591

## Notes

Fixed in 9cda1e19 (PR #219): maintain takes relist_new_dirs; a create in a shallow directory is relisted by the plan when verification will not. Test: the_consumer_keeps_a_plan_complete_as_the_tree_changes.
