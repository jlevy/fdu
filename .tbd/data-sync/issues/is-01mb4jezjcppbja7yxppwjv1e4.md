---
type: is
id: is-01mb4jezjcppbja7yxppwjv1e4
title: "PR #519 A18: Require complete graph stream envelope (header + summary + exit) before declaring success"
kind: bug
status: closed
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels: []
dependencies: []
parent_id: is-01mb4jd4bn5y6vw5dq7svwyrqy
review: null
created_at: 2026-12-30T22:52:18.379Z
updated_at: 2026-12-30T23:13:22.726Z
closed_at: 2026-12-30T23:13:22.726Z
close_reason: "Fixed in commit d6bce5375 on PR #519; disposition reply posted at https://github.com/jlevy/fdu/pull/519#issuecomment-8237650225 and CI run 52857710801 passed (21/21)."
resolution: null
duplicate_of: null
---
Severity: High. PR #519 Review A (https://github.com/jlevy/fdu/pull/519#issuecomment-8235810428). Refs: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md:691-701. Specify and test complete-envelope validation (one header, one terminal summary, record order, counts, references, coverage, exit status) distinguishing valid empty, partial, truncated, cancelled, and failed runs.
