---
type: is
id: is-01m96cg9j79hqgq5n3swxk67mz
title: Qualify the semantic stack on current main
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m93nj7aynx7fwbb10yjawjf5
hold: null
hold_until: null
created_at: 2026-12-06T19:15:15.142Z
updated_at: 2026-12-06T19:15:15.780Z
started_at: 2026-12-06T19:15:15.779Z
---
Review and test the exact semantic stack integration before landing after main adds commits above its #229 fork point. Keep stack history additive and compare the tested and hosted trees at each landing point. Retain the current-main merge preview and targeted checks, then run the full gates required for each landed layer.
