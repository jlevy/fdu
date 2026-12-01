---
type: is
id: is-01m8qqfh3axv6sxpsne0f5dgxm
title: "PR #230 A1: inclusive max_work statement does not hold for tree pages"
kind: bug
status: closed
priority: 2
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qqf47h7r79p3ekvdf0ahdg
hold: null
hold_until: null
created_at: 2026-12-01T02:38:27.946Z
updated_at: 2026-12-01T04:00:37.553Z
started_at: 2026-12-01T02:38:47.162Z
closed_at: 2026-12-01T04:00:37.553Z
close_reason: "Fixed in 5993e8ac (PR #230 A1): tree allowance exception documented in Rust, Python, architecture, changelog. Reply: https://github.com/jlevy/fdu/pull/230#issuecomment-7300271012"
resolution: null
duplicate_of: null
---
Medium. engine_contract.rs:815-823 (PageRequest::max_work), fdu-py opened.py:507-513 (Page.max_work), fdu-engine-architecture.md:846-848. A tree page that has not returned a row reads past max_work (collect_children, opened/read.rs:939-944). Review: https://github.com/jlevy/fdu/pull/230 (review A).
