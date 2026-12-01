---
type: is
id: is-01m8qzw4h3jy3ccdbkbvrw89mk
title: "PR #231 B1: every read in its work allowance overstates the bound for tree pages"
kind: bug
status: closed
priority: 3
version: 4
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qzv9jasvpp1cmd2btgtsqg
hold: null
hold_until: null
created_at: 2026-12-01T05:05:09.667Z
updated_at: 2026-12-01T16:53:04.088Z
started_at: 2026-12-01T05:05:16.196Z
closed_at: 2026-12-01T16:53:04.088Z
close_reason: "Fixed in a24ddb89 (PR #231); review C approves; CI 46685899287 green."
resolution: null
duplicate_of: null
---
Low. crates/fdu-core/src/opened.rs:203, :210-212 and crates/fdu-py/README.md:439, :446-448 contradict the #230 tree-page allowance statement; name tree pages among the costs. Review: https://github.com/jlevy/fdu/pull/231#issuecomment-7300777099

## Notes

Fixed locally in a24ddb89 on claude/fdu-up-e2-exported-bounds (flat pages, counts, reports bounded; tree pages a third cost). Head 4898b190. NOT PUSHED; close after push and reply.
