---
type: is
id: is-01mb4je6fcerewyn5cp0cj0xey
title: "PR #519 A9: Invalidation needs prefix-tombstone and non-file eviction semantics end to end"
kind: bug
status: closed
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels: []
dependencies: []
parent_id: is-01mb4jd4bn5y6vw5dq7svwyrqy
review: null
created_at: 2026-12-30T22:51:52.683Z
updated_at: 2026-12-30T23:13:22.665Z
closed_at: 2026-12-30T23:13:22.665Z
close_reason: "Fixed in commit d6bce5375 on PR #519; disposition reply posted at https://github.com/jlevy/fdu/pull/519#issuecomment-8237650225 and CI run 52857710801 passed (21/21)."
resolution: null
duplicate_of: null
---
Severity: High. PR #519 Review A (https://github.com/jlevy/fdu/pull/519#issuecomment-8235810428). Refs: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md:412-432. Define ordered removed_subtrees prefix tombstone applied before surviving upserts, preserve through Impact::merge, specify unconditional leaf eviction on non-file upserts, and distinguish aggregate-only ancestors.
