---
type: is
id: is-01m8q9zn41kp8wzhwry1wfanwr
title: "PR #227 A4: a listed directory or symlink row is cloned and the original dropped"
kind: bug
status: open
priority: 3
version: 7
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: null
labels: []
dependencies: []
parent_id: is-01m8pvv98qtse81qex61mre9b8
hold: null
hold_until: null
created_at: 2026-11-30T22:42:36.289Z
updated_at: 2026-12-30T15:54:19.238Z
started_at: 2026-11-30T22:43:30.599Z
---
Low suggestion. crates/fdu-core/src/query/query_report.rs:3154 walked.rows.push(row.clone()...) clones every listed row although only a listed file is also kept as a member; push by value unless kind is File. Predates #227. Review: https://github.com/jlevy/fdu/pull/227#issuecomment-7294021611

## Notes

2026-12-30 (#516 Track C): Cleared stale delegate claude-code@vm. Still deferred to the next report-walk touch (fdu-2lvx or fdu-uat2).
