---
type: is
id: is-01m90yhtn6vkmz8aa45de5bkk5
title: "Recorder review A1: reject unknown metrics on invalid empty jobs"
kind: bug
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m90xqr8pqzxwz6ee2ftj2efy
hold: null
hold_until: null
created_at: 2026-12-04T16:35:13.189Z
updated_at: 2026-12-04T16:35:29.579Z
started_at: 2026-12-04T16:35:29.579Z
---
Independent review A1 of local recorder commit 9290fa14019770715a5ac66981d83cd51d95d751 found that direct Experiment validation accepts primary_metric=wall_typo for blocked/null-headline jobs with empty metrics and an invalid count. Narrow the exception in explorations/benchmarks/realtree/experiment.py to existing LEDGER_METRICS and add a failing direct-model regression in tests/test_validate.py. Coordinator supplied the review in chat; no review URL or severity was included.
