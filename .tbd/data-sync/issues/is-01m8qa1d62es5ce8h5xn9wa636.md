---
type: is
id: is-01m8qa1d62es5ce8h5xn9wa636
title: "PR #224 B1: a filtered report builds every section before checking its work allowance"
kind: bug
status: closed
priority: 1
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qa16sdncx3v6rxjb95bs2n
hold: null
hold_until: null
created_at: 2026-11-30T22:43:33.698Z
updated_at: 2026-11-30T23:43:02.106Z
started_at: 2026-11-30T22:43:37.459Z
closed_at: 2026-11-30T23:43:02.106Z
close_reason: "Fixed in 7b2be3cd on PR #224; disposition reply https://github.com/jlevy/fdu/pull/224#issuecomment-7295443003"
resolution: null
duplicate_of: null
---
High, blocks merge. crates/fdu-core/src/opened/read.rs:314-332: report_in_shaped builds every section, then refuses when rows + maintained > max_work, so max_work no longer bounds rows read (64 files, 8 views, max_work 64 -> Limit rows_visited 513). Contract: engine_contract.rs:1072. Test read.rs:1283 pins the overrun. Fix: price shaping from the walk's collection sizes before building sections. Review: https://github.com/jlevy/fdu/pull/224#issuecomment-7293860941
