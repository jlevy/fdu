---
type: is
id: is-01m8qa1dhdvanyb9n3tshwtnb0
title: "PR #224 B2: a walked tree's shaping charge is not the rows the tree reads"
kind: bug
status: closed
priority: 2
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qa16sdncx3v6rxjb95bs2n
hold: null
hold_until: null
created_at: 2026-11-30T22:43:34.061Z
updated_at: 2026-11-30T23:43:02.384Z
started_at: 2026-11-30T22:43:37.707Z
closed_at: 2026-11-30T23:43:02.383Z
close_reason: "Fixed in 7b2be3cd on PR #224; disposition reply https://github.com/jlevy/fdu/pull/224#issuecomment-7295443003"
resolution: null
duplicate_of: null
---
Medium. crates/fdu-core/src/query/query_report.rs:2241: tree charged visible + visible_files, but child_rows iterates every child of each expanded directory (under-charge in wide dirs), and visible includes the root (+1 over the base: 64 files refused at max_work 128). Contradicts query_report.rs:2235-2236 and the PR's 'never larger' claim. Review: https://github.com/jlevy/fdu/pull/224#issuecomment-7293860941
