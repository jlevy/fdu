---
type: is
id: is-01m8qry7yqeswbr0wy32dpyq5n
title: "PR #233 C1: refresh walks a directory the root did not hold as one without announcing Reconciling"
kind: bug
status: closed
priority: 1
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qry6hbzcdpwrvn5rxb9027
hold: null
hold_until: null
created_at: 2026-12-01T03:03:58.678Z
updated_at: 2026-12-01T04:00:42.729Z
started_at: 2026-12-01T03:04:07.596Z
closed_at: 2026-12-01T04:00:42.728Z
close_reason: "Fixed in 49508e2c (PR #233 C1, option a): Index::announce_reconcile at the pass's own epoch; tests for new dir and file-to-dir. Reply: https://github.com/jlevy/fdu/pull/233#issuecomment-7300271748"
resolution: null
duplicate_of: null
---
High. index.rs:3906-3909, fdu-engine-architecture.md:734-736, opened.rs:434-437. Coordinator decision: option (a), mark the scope Reconciling at the pass's own started_at epoch once the walk finds a directory. Review: https://github.com/jlevy/fdu/pull/233#issuecomment-7299156905
