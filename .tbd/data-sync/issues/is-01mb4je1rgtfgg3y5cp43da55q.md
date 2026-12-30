---
type: is
id: is-01mb4je1rgtfgg3y5cp43da55q
title: "PR #519 A1: Live page chain cannot promise last version's snapshot"
kind: bug
status: closed
priority: 0
version: 2
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels: []
dependencies: []
parent_id: is-01mb4jd4bn5y6vw5dq7svwyrqy
review: null
created_at: 2026-12-30T22:51:47.854Z
updated_at: 2026-12-30T23:13:22.600Z
closed_at: 2026-12-30T23:13:22.600Z
close_reason: "Fixed in commit d6bce5375 on PR #519; disposition reply posted at https://github.com/jlevy/fdu/pull/519#issuecomment-8237650225 and CI run 52857710801 passed (21/21)."
resolution: null
duplicate_of: null
---
Severity: Blocker. PR #519 Review A (https://github.com/jlevy/fdu/pull/519#issuecomment-8235810428). Refs: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md:230-248, 662-665; crates/fdu-core/src/opened/read.rs:41-48. Drop exact-replay-to-last promise for ContinuePolicy::Resume; specify ordered live enumeration from first_version, explicit mixed-chain reporting, current-version rereads, and resync rules.
