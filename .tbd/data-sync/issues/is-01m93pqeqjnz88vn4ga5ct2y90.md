---
type: is
id: is-01m93pqeqjnz88vn4ga5ct2y90
title: Preserve a missing paired effect in the performance ledger
kind: bug
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m93p2s2gjn2d1esxgjtk6tc4
created_at: 2026-12-05T18:16:12.273Z
updated_at: 2026-12-05T18:16:12.273Z
---
Independent #353 review reproduces an inconclusive comparison with one valid pair and per-arm medians, but no paired wall metric. Recorder takes a blocked decision yet fills paired change_pct=0.0 and pairs=0 through the legacy fallback. Retain the raw run and null verdict. Emit no measured comparison metric without a paired result, preserve true measured zeros, and keep all-invalid records and accepted-decision checks intact.
