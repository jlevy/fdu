---
type: is
id: is-01m90yhtn6vkmz8aa45de5bkk5
title: "Recorder review A1: reject unknown metrics on invalid empty jobs"
kind: bug
status: closed
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m90xqr8pqzxwz6ee2ftj2efy
hold: null
hold_until: null
review: null
created_at: 2026-12-04T16:35:13.189Z
updated_at: 2026-12-04T16:36:25.467Z
started_at: 2026-12-04T16:35:29.579Z
closed_at: 2026-12-04T16:36:25.466Z
close_reason: A1 fixed and confirmed by failing-before/passing-after direct-model regression plus canonical retained-run proof.
resolution: null
duplicate_of: null
---
Independent review A1 of local recorder commit 9290fa14019770715a5ac66981d83cd51d95d751 found that direct Experiment validation accepts primary_metric=wall_typo for blocked/null-headline jobs with empty metrics and an invalid count. Narrow the exception in explorations/benchmarks/realtree/experiment.py to existing LEDGER_METRICS and add a failing direct-model regression in tests/test_validate.py. Coordinator supplied the review in chat; no review URL or severity was included.

## Notes

A1 fixed in 1741a56dc5b1fd955c0179192aab482f11c93490: the empty invalid-job exception now requires primary_metric membership in existing LEDGER_METRICS. The direct-model regression test_an_invalid_empty_job_still_refuses_an_unknown_metric failed before the guard (ValidationError not raised), then passed. All 26 focused recorder/headline/model tests pass in 0.021s; repository-configured lint and format for test_validate.py and git diff --check pass. One canonical blocked proof at the fix commit passed schema and model validation with seven jobs, 280 invalid samples, and null headline; the retained raw SHA-256 remains e2f47fabd90016aced064a2d5735d9cf4d2495cb574b15ce7e156e02307d2176. Evidence retained under record-fully-invalid-performance/proof-a1.json. Local commit only; no builds, broad suites, push or published disposition. Coordinator owns review reconfirmation and integration.
