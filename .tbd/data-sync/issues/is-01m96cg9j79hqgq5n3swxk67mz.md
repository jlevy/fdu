---
type: is
id: is-01m96cg9j79hqgq5n3swxk67mz
title: Qualify the semantic stack on current main
kind: task
status: in_progress
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m93nj7aynx7fwbb10yjawjf5
child_order_hints:
  - is-01m98v1r89efhvfvcyhx00sn54
hold: null
hold_until: null
created_at: 2026-12-06T19:15:15.142Z
updated_at: 2026-12-07T18:07:56.163Z
started_at: 2026-12-06T19:15:15.779Z
---
Review and test the exact semantic stack integration before landing after main adds commits above its #229 fork point. Keep stack history additive and compare the tested and hosted trees at each landing point. Retain the current-main merge preview and targeted checks, then run the full gates required for each landed layer.

## Notes

Git merge previews for all 208 published layer heads against main 0ffc7b9ac95ea00b6bc4d878a1234ae1ac419a30 produced no conflicts. Latest combined #464 tree 5822d11620d3f1830547f133270200a1a99a8215 was materialized with the exact vendored submodule. Supply-chain, demo gate, docs-format and both directory-query cases passed there. Full exact integrated check and hosted tree validation at landing remain due. No published branch moved. Evidence E/guided-stack-review-audit/current-main-integration-preview-20261206.json and current-main-integration-qa/qualify.log.

Preview reverified #465 as the 209th clean merge against current main, combined tree 1ecd44c5a75b1920e75c6e3197e0329f620939f1. Targeted runtime/tooling checks above were completed on the combined #464 tree. E/guided-stack-review-audit/current-main-integration-preview-through-465.json.
