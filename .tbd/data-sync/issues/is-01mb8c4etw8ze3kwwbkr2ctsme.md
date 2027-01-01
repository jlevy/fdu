---
type: is
id: is-01mb8c4etw8ze3kwwbkr2ctsme
title: Wire C and C++ graph extraction across CLI, Python, docs, portable goldens, and parity
kind: feature
status: in_progress
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2027-01-01-fdu-c-cpp-graph-extraction.md
delegate: antigravity-7b791e1d@spud10.local
labels:
  - graph-extraction
dependencies: []
parent_id: is-01mb8c4csvtpggmjs77nd0scsb
hold: null
hold_until: null
created_at: 2027-01-01T10:18:39.835Z
updated_at: 2027-01-01T12:37:27.934Z
started_at: 2027-01-01T12:05:46.680Z
---
Update CLI help/docs/SKILL.md, Python _api.py/README/tests, user and architecture docs, portable goldens in cli-surface.tryscript.md, and only the --docs hunks of tests/parity/deviations-python.diff; verify full make check and make cross-lint.

## Notes

Delivered on Stack #529 PR #530 (branch feat/c-cpp-surfaces-and-docs, commit 5e63fada6). Local make check passed (CLI, Python, docs, goldens, portability, parity). Left open pending PR #530 merge.
