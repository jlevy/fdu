---
type: is
id: is-01m98sjbm141yqfyg8bzw4kx2g
title: Preserve Python graph declaration caps and bounded compiler reads
kind: bug
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m93nj7aynx7fwbb10yjawjf5
hold: null
hold_until: null
review: null
created_at: 2026-12-07T17:42:03.133Z
updated_at: 2026-12-07T22:41:33.436Z
started_at: 2026-12-07T17:45:15.962Z
closed_at: 2026-12-07T22:41:33.436Z
close_reason: "Stabilized in draft PR #483 (head 4ba3c8433, independent Review B APPROVE #issuecomment-7493634150); declaration cap, composite worker lifecycle, non-readinto chunk-bound, and installed-wheel smoke tests verified end-to-end in PR #487 (27/27 CI green)."
resolution: null
duplicate_of: null
---
Fresh Astra review of #478 at #482 found that a worker declaration cap was presented as an operational provider failure and that a short buffered read allocated the entire declared body. Preserve typed capped coverage and verify short read allocation on the deployed buffered stream.
