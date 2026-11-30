---
type: is
id: is-01m8q9zk1t57svz0c4g3aksq2m
title: "PR #226 A1: row-order test cannot detect swaps of three same-valued field pairs"
kind: bug
status: closed
priority: 2
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8q9z31s1kztq1nr5ej1fwvb
hold: null
hold_until: null
created_at: 2026-11-30T22:42:34.170Z
updated_at: 2026-11-30T23:39:28.725Z
started_at: 2026-11-30T22:43:28.636Z
closed_at: 2026-11-30T23:39:28.725Z
close_reason: "Fixed in 8d76bfa4: fixture gives every field a distinct value; all 50 wire swaps and a binding-level family/group swap fail the test; make check passed. Reply https://github.com/jlevy/fdu/pull/226#issuecomment-7295375318"
resolution: null
duplicate_of: null
---
Medium. crates/fdu-py/tests/test_opened_rows.py:3-6, 73-80, 102-106: logical/canonical extension both .rs, family_id/group_id both None, rollup all/unignored identical. Review: https://github.com/jlevy/fdu/pull/226#issuecomment-7294021299
