---
type: is
id: is-01m96cg9j79hqgq5n3swxk67mz
title: Qualify the semantic stack on current main
kind: task
status: in_progress
priority: 2
version: 7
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
updated_at: 2026-12-09T02:23:27.653Z
started_at: 2026-12-06T19:15:15.779Z
---
Review and test the exact semantic stack integration before landing after main adds commits above its #229 fork point. Keep stack history additive and compare the tested and hosted trees at each landing point. Retain the current-main merge preview and targeted checks, then run the full gates required for each landed layer.

## Notes

2026-12-08: Final stabilization PR #488 (d7bf8d991) linked onto Stack #458, exact-head Reviews A/B/C/D approved, make cross-lint 5/5 targets + 25/25 hosted CI green, marked ready. All 232 open PRs across #240 (100), #357 (100), and #458 (32) are ready (0 drafts) and merge cleanly with origin/main (da662cc5a) with 0 conflicts (tree 776218666fb2b6f72b196464a76a57eed72bfe36). Ready for maintainer merge authorization.
