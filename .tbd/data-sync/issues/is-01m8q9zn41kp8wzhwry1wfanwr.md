---
type: is
id: is-01m8q9zn41kp8wzhwry1wfanwr
title: "PR #227 A4: a listed directory or symlink row is cloned and the original dropped"
kind: bug
status: in_progress
priority: 3
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8pvv98qtse81qex61mre9b8
hold: null
hold_until: null
created_at: 2026-11-30T22:42:36.289Z
updated_at: 2026-11-30T23:04:32.556Z
started_at: 2026-11-30T22:43:30.599Z
---
Low suggestion. crates/fdu-core/src/query/query_report.rs:3154 walked.rows.push(row.clone()...) clones every listed row although only a listed file is also kept as a member; push by value unless kind is File. Predates #227. Review: https://github.com/jlevy/fdu/pull/227#issuecomment-7294021611

## Notes

Deferred from review A4 on #227 (https://github.com/jlevy/fdu/pull/227#issuecomment-7294670719): waits on the next code change to the report walk, such as fdu-uat2.
