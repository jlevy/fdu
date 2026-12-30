---
type: is
id: is-01mb4je765ta2026xfzedyzqk5
title: "PR #519 A10: Three independent Impact bounds can overflow legacy dirty_paths"
kind: bug
status: closed
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels: []
dependencies: []
parent_id: is-01mb4jd4bn5y6vw5dq7svwyrqy
review: null
created_at: 2026-12-30T22:51:53.412Z
updated_at: 2026-12-30T23:13:22.671Z
closed_at: 2026-12-30T23:13:22.671Z
close_reason: "Fixed in commit d6bce5375 on PR #519; disposition reply posted at https://github.com/jlevy/fdu/pull/519#issuecomment-8237650225 and CI run 52857710801 passed (21/21)."
resolution: null
duplicate_of: null
---
Severity: High. PR #519 Review A (https://github.com/jlevy/fdu/pull/519#issuecomment-8235810428). Refs: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md:414-429, 747-757; engine_contract.rs:2056-2066. Make structured Impact authoritative at 0.9.0 and retire dirty_paths (or expose conservative escalation conversion); collapse removals at source before overflow; enforce reread bound <= MAX_LOOKUP_PATHS.
