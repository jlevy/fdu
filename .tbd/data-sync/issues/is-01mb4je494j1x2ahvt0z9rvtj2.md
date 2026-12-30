---
type: is
id: is-01mb4je494j1x2ahvt0z9rvtj2
title: "PR #519 A5: One Filter struct still allows Flat/Aggregate vs Report disagreement"
kind: bug
status: closed
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels: []
dependencies: []
parent_id: is-01mb4jd4bn5y6vw5dq7svwyrqy
review: null
created_at: 2026-12-30T22:51:50.435Z
updated_at: 2026-12-30T23:13:22.638Z
closed_at: 2026-12-30T23:13:22.638Z
close_reason: "Fixed in commit d6bce5375 on PR #519; disposition reply posted at https://github.com/jlevy/fdu/pull/519#issuecomment-8237650225 and CI run 52857710801 passed (21/21)."
resolution: null
duplicate_of: null
---
Severity: High. PR #519 Review A (https://github.com/jlevy/fdu/pull/519#issuecomment-8235810428). Refs: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md:261-305, 668-672; opened/read.rs:556-571; query/query_subtrees.rs:80-109. Compile Filter once in core; separate admission, traversal pruning, and structural context; unify excluded-ancestor pruning and specify explicit directory size/time semantics with witness fixtures.
