---
type: is
id: is-01mb4jeyh25bnf0fegfm3m3wkr
title: "PR #519 A16: File-to-symbol joins need lossless root-relative identity and manifest root mapping"
kind: bug
status: closed
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels: []
dependencies: []
parent_id: is-01mb4jd4bn5y6vw5dq7svwyrqy
review: null
created_at: 2026-12-30T22:52:17.313Z
updated_at: 2026-12-30T23:13:22.711Z
closed_at: 2026-12-30T23:13:22.711Z
close_reason: "Fixed in commit d6bce5375 on PR #519; disposition reply posted at https://github.com/jlevy/fdu/pull/519#issuecomment-8237650225 and CI run 52857710801 passed (21/21)."
resolution: null
duplicate_of: null
---
Severity: High. PR #519 Review A (https://github.com/jlevy/fdu/pull/519#issuecomment-8235810428). Refs: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md:296-299; graph.rs:62-103. Publish canonical root-relative portable identity on one-shot file rows and graph file records (or document lossless join via graph keys + report_position + snapshot), keep display paths separate, never leak absolute roots, test colliding names and reversed roots.
