---
type: is
id: is-01m8qa1dwpsskyr4s2ytw6kexq
title: "PR #224 B3: a files-only tree on a partial index runs an uncharged measurement pass"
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
created_at: 2026-11-30T22:43:34.422Z
updated_at: 2026-11-30T23:43:02.691Z
started_at: 2026-11-30T22:43:37.956Z
closed_at: 2026-11-30T23:43:02.691Z
close_reason: "Fixed in 7b2be3cd on PR #224; disposition reply https://github.com/jlevy/fdu/pull/224#issuecomment-7295443003"
resolution: null
duplicate_of: null
---
Medium, pre-existing. crates/fdu-core/src/opened/read.rs:384-385, 412-419: report_work charges a second pass only when kinds is empty or contains Dir, but RootRead::new also measures subtrees when a walked tree runs on an index where every_subtree_listed is false (query_report.rs:2192-2197). Fix: one helper both call. Review: https://github.com/jlevy/fdu/pull/224#issuecomment-7293860941
