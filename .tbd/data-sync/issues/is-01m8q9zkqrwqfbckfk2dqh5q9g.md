---
type: is
id: is-01m8q9zkqrwqfbckfk2dqh5q9g
title: "PR #226 A3: PartitionRollUpSummary crosses the binding in two encodings"
kind: bug
status: closed
priority: 3
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8q9z31s1kztq1nr5ej1fwvb
hold: null
hold_until: null
created_at: 2026-11-30T22:42:34.872Z
updated_at: 2026-11-30T23:39:29.351Z
started_at: 2026-11-30T22:43:29.263Z
closed_at: 2026-11-30T23:39:29.351Z
close_reason: "Fixed in 8d76bfa4: entry_row's comment names partition_rollup_dict as the second RollUpSummary encoding. Reply https://github.com/jlevy/fdu/pull/226#issuecomment-7295375318"
resolution: null
duplicate_of: null
---
Low suggestion. Rows carry it positionally (entry_row) while the RollUp projection still sends partition_rollup_dict (crates/fdu-py/src/opened_binding.rs:661-669, decoded by _partition_rollup in python/fdu/opened.py:974-976); a field added to RollUpSummary (#223 U8) must update both. Review: https://github.com/jlevy/fdu/pull/226#issuecomment-7294021299
