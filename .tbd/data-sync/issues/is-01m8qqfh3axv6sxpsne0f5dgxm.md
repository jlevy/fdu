---
type: is
id: is-01m8qqfh3axv6sxpsne0f5dgxm
title: "PR #230 A1: inclusive max_work statement does not hold for tree pages"
kind: bug
status: in_progress
priority: 2
version: 2
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qqf47h7r79p3ekvdf0ahdg
hold: null
hold_until: null
created_at: 2026-12-01T02:38:27.946Z
updated_at: 2026-12-01T02:38:47.162Z
started_at: 2026-12-01T02:38:47.162Z
---
Medium. engine_contract.rs:815-823 (PageRequest::max_work), fdu-py opened.py:507-513 (Page.max_work), fdu-engine-architecture.md:846-848. A tree page that has not returned a row reads past max_work (collect_children, opened/read.rs:939-944). Review: https://github.com/jlevy/fdu/pull/230 (review A).
