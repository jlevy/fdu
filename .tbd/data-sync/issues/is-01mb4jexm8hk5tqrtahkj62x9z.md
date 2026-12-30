---
type: is
id: is-01mb4jexm8hk5tqrtahkj62x9z
title: "PR #519 A15: Export visitor starts too late for graph filtering; push into capture scope"
kind: bug
status: closed
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels: []
dependencies: []
parent_id: is-01mb4jd4bn5y6vw5dq7svwyrqy
review: null
created_at: 2026-12-30T22:52:16.389Z
updated_at: 2026-12-30T23:13:22.704Z
closed_at: 2026-12-30T23:13:22.704Z
close_reason: "Fixed in commit d6bce5375 on PR #519; disposition reply posted at https://github.com/jlevy/fdu/pull/519#issuecomment-8237650225 and CI run 52857710801 passed (21/21)."
resolution: null
duplicate_of: null
---
Severity: High. PR #519 Review A (https://github.com/jlevy/fdu/pull/519#issuecomment-8235810428). Refs: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md:456-477; cli_graph_extraction.rs:129-157; query_request.rs:1513-1522; _api.py:778-810. Bind Filter once; push eligible restrictions into capture via Scope.population and Request::validate before analyzers run; narrow-only export filter; separate control/metadata work from source opens/parses.
