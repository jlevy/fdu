---
type: is
id: is-01m8qzw3m58x6g529tpye8nhpe
title: "PR #230 B1: a resumed tree page can stop before its first row at the level step"
kind: bug
status: in_progress
priority: 2
version: 2
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qzv9jasvpp1cmd2btgtsqg
hold: null
hold_until: null
created_at: 2026-12-01T05:05:08.741Z
updated_at: 2026-12-01T05:05:15.569Z
started_at: 2026-12-01T05:05:15.569Z
---
Medium. engine_contract.rs:823-824, fdu-py/python/fdu/opened.py:512-513, fdu-engine-architecture.md:849-850, CHANGELOG.md:34-35 say a tree page never stops before its first row; the level-step check at opened/read.rs:723 lacks the rows.is_empty() guard collect_children has at :944. Review: https://github.com/jlevy/fdu/pull/230#issuecomment-7300776845
