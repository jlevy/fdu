---
type: is
id: is-01m96cg9j79hqgq5n3swxk67mz
title: Qualify the semantic stack on current main
kind: task
status: in_progress
priority: 2
version: 6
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
updated_at: 2026-12-09T00:12:24.779Z
started_at: 2026-12-06T19:15:15.779Z
---
Review and test the exact semantic stack integration before landing after main adds commits above its #229 fork point. Keep stack history additive and compare the tested and hosted trees at each landing point. Retain the current-main merge preview and targeted checks, then run the full gates required for each landed layer.

## Notes

2026-12-08: Stack advanced to 231 formally linked PRs through #487 (8d1c5a4a3) across #240 (100), #357 (100), #458 (31); #487 linked into #458 and 27/27 hosted CI green; duplicate serde_json bead fdu-rf81 closed. git merge-tree with origin/main (da662cc5a) has 0 conflicts (tree c08776e8965f3c0ea5594a8dab8ccaebfc3b2a03). Full local make check on exact merged origin/main+#487 tree running on spud-ext3.
