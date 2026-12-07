---
type: is
id: is-01m98sjbm141yqfyg8bzw4kx2g
title: Preserve Python graph declaration caps and bounded compiler reads
kind: bug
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
created_at: 2026-12-07T17:42:03.133Z
updated_at: 2026-12-07T17:45:15.981Z
started_at: 2026-12-07T17:45:15.962Z
---
Fresh Astra review of #478 at #482 found that a worker declaration cap was presented as an operational provider failure and that a short buffered read allocated the entire declared body. Preserve typed capped coverage and verify short read allocation on the deployed buffered stream.
