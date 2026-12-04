---
type: is
id: is-01m90xqr8pqzxwz6ee2ftj2efy
title: Record blocked performance cells with no valid pairs
kind: bug
status: in_progress
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m8yffq6bcn9zf4r887f21j6m
child_order_hints:
  - is-01m90yhtn6vkmz8aa45de5bkk5
hold: null
hold_until: null
review: pending
review_changed_at: 2026-12-04T16:29:24.880Z
created_at: 2026-12-04T16:20:58.773Z
updated_at: 2026-12-04T16:35:13.189Z
started_at: 2026-12-04T16:21:09.038Z
---
Fix canonical benchmarks.realtree.record handling of metrics whose named key is present with a null value after every timed sample is invalid. Preserve errors for absent metrics and accepted decisions based on invalid data. Add focused regression and reproduce with the retained isolated empty-sink raw run without modifying it. No broad ledger or experiment artifact ID assignment in this change.

## Notes

Implemented locally in commit 9290fa14019770715a5ac66981d83cd51d95d751 on codex/record-fully-invalid-perf-cell, based on f79b0561f2b99c23ecc7b515824cba76f16faaad. Four files, 58 insertions and 2 deletions. The recorder distinguishes an absent metric name from a present null comparison. The model permits an invalid empty job with a null headline for nonaccepted decisions; numeric claims, accepted verdicts, missing populated metrics and empty jobs without invalid samples remain refused.

Validation: 25 focused InconclusiveCellRecordingTests, HeadlineSelectionTests and VerdictConsistencyTests passed in 0.019s with existing Pydantic 2.13.4. Repository-configured lint and format pass for test_validate.py, the touched file covered by PYTHON_LINT_PATHS. A supplemental four-file lint comparison has no new diagnostics against the base (the older harness files retain their inherited style diagnostics). git diff --check passed. No builds, installs or push; full handoff gate deferred during the coordinator's timing run.

Canonical benchmarks.realtree.record proof on the retained run-isolated-empty-sink-20261204T155046Z.json: blocked exit 0, validated against fdu.performance:Experiment/v1, seven jobs, 280 invalid samples and null headline. The accepted attempt and misspelled-metric attempt exit 2 before writing. Receipt SHA-256 is unchanged: e2f47fabd90016aced064a2d5735d9cf4d2495cb574b15ce7e156e02307d2176. Durable proof is retained in the session evidence directory under record-fully-invalid-performance/proof.json. The external temporary artifact uses only the established exp-042 regression fixture identity; no production experiment ID was allocated and no ledgers were changed. Ready for independent review and stack integration.
