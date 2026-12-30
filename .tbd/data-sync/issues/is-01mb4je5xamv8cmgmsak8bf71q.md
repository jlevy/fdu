---
type: is
id: is-01mb4je5xamv8cmgmsak8bf71q
title: "PR #519 A8: Bounded change poll needs state at the cut, not current head"
kind: bug
status: closed
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels: []
dependencies: []
parent_id: is-01mb4jd4bn5y6vw5dq7svwyrqy
review: null
created_at: 2026-12-30T22:51:52.104Z
updated_at: 2026-12-30T23:13:22.659Z
closed_at: 2026-12-30T23:13:22.659Z
close_reason: "Fixed in commit d6bce5375 on PR #519; disposition reply posted at https://github.com/jlevy/fdu/pull/519#issuecomment-8237650225 and CI run 52857710801 passed (21/21)."
resolution: null
duplicate_of: null
---
Severity: High. PR #519 Review A (https://github.com/jlevy/fdu/pull/519#issuecomment-8235810428). Refs: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md:396-410; engine_contract.rs:1423-1434; index.rs:4816-4826. Iterate borrowed journal to cut without cloning tail, fold impact in place, return (cursor, version, state) at last included commit, and expose later head separately.
