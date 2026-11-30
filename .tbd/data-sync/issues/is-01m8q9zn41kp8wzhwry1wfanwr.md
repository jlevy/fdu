---
type: is
id: is-01m8q9zn41kp8wzhwry1wfanwr
title: "PR #227 A4: a listed directory or symlink row is cloned and the original dropped"
kind: bug
status: open
priority: 3
version: 1
labels: []
dependencies: []
parent_id: is-01m8q9z3c2z2s1dn0qm27m5em0
created_at: 2026-11-30T22:42:36.289Z
updated_at: 2026-11-30T22:42:36.289Z
---
Low suggestion. crates/fdu-core/src/query/query_report.rs:3154 walked.rows.push(row.clone()...) clones every listed row although only a listed file is also kept as a member; push by value unless kind is File. Predates #227. Review: https://github.com/jlevy/fdu/pull/227#issuecomment-7294021611
