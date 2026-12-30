---
type: is
id: is-01mb4je3pjt6q78jmr2bm319qx
title: "PR #519 A4: Pin copy budget contradicts unconditional liveness"
kind: bug
status: closed
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels: []
dependencies: []
parent_id: is-01mb4jd4bn5y6vw5dq7svwyrqy
review: null
created_at: 2026-12-30T22:51:49.840Z
updated_at: 2026-12-30T23:13:22.631Z
closed_at: 2026-12-30T23:13:22.631Z
close_reason: "Fixed in commit d6bce5375 on PR #519; disposition reply posted at https://github.com/jlevy/fdu/pull/519#issuecomment-8237650225 and CI run 52857710801 passed (21/21)."
resolution: null
duplicate_of: null
---
Severity: High. PR #519 Review A (https://github.com/jlevy/fdu/pull/519#issuecomment-8235810428). Refs: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md:52-54, 191-219; crates/fdu-core/src/index.rs:1062-1115; opened/read.rs:183-199. State measurable normal-load guarantee and explicit pressure policy, charge transitive bytes beyond 96-byte Slot, address 1M-row Flat/Aggregate guard holds, keep one read-only interface and off-lock capacity observation.
