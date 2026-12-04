---
type: is
id: is-01m90xqr8pqzxwz6ee2ftj2efy
title: Record blocked performance cells with no valid pairs
kind: bug
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m8yffq6bcn9zf4r887f21j6m
hold: null
hold_until: null
created_at: 2026-12-04T16:20:58.773Z
updated_at: 2026-12-04T16:21:09.039Z
started_at: 2026-12-04T16:21:09.038Z
---
Fix canonical benchmarks.realtree.record handling of metrics whose named key is present with a null value after every timed sample is invalid. Preserve errors for absent metrics and accepted decisions based on invalid data. Add focused regression and reproduce with the retained isolated empty-sink raw run without modifying it. No broad ledger or experiment artifact ID assignment in this change.
