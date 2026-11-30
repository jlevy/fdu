---
type: is
id: is-01m8qab9hzmxyydcfmkgcmmqm3
title: "PR #219 A2: with relist_new_dirs false, a directory created in a shallow directory is never relisted (Medium)"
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
created_at: 2026-11-30T22:48:57.663Z
updated_at: 2026-11-30T22:49:06.489Z
started_at: 2026-11-30T22:49:06.489Z
---
crates/fdu-core/src/watch.rs:231,406,456-458,495,1649. Review: https://github.com/jlevy/fdu/pull/219#issuecomment-7293998591
