---
type: is
id: is-01mb4je7vc6tt037dzetg5g5zk
title: "PR #519 A11: Make loss of observation a durable, typed state separate from Freshness and Issues"
kind: bug
status: closed
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels: []
dependencies: []
parent_id: is-01mb4jd4bn5y6vw5dq7svwyrqy
review: null
created_at: 2026-12-30T22:51:54.090Z
updated_at: 2026-12-30T23:13:22.677Z
closed_at: 2026-12-30T23:13:22.677Z
close_reason: "Fixed in commit d6bce5375 on PR #519; disposition reply posted at https://github.com/jlevy/fdu/pull/519#issuecomment-8237650225 and CI run 52857710801 passed (21/21)."
resolution: null
duplicate_of: null
---
Severity: Medium. PR #519 Review A (https://github.com/jlevy/fdu/pull/519#issuecomment-8235810428). Refs: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md:434-452; opened.rs:643-655, 778-782. Add durable ObservationState (Disabled/Starting/Active/Unavailable) separate from Coverage/Freshness/Issues; classify recoverable vs fatal failures; define worker teardown and clean close.
