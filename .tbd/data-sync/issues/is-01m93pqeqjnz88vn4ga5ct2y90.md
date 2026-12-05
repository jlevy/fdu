---
type: is
id: is-01m93pqeqjnz88vn4ga5ct2y90
title: Preserve a missing paired effect in the performance ledger
kind: bug
status: closed
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m93p2s2gjn2d1esxgjtk6tc4
hold: null
hold_until: null
review: null
created_at: 2026-12-05T18:16:12.273Z
updated_at: 2026-12-05T19:22:58.535Z
started_at: 2026-12-05T18:17:34.106Z
closed_at: 2026-12-05T19:22:58.534Z
close_reason: "Implemented and verified on exact #446 at 1d9ad279, including full local and hosted gates. Lower #353 landing dependency remains open in fdu-c3ib."
resolution: null
duplicate_of: null
---
Independent #353 review reproduces an inconclusive comparison with one valid pair and per-arm medians, but no paired wall metric. Recorder takes a blocked decision yet fills paired change_pct=0.0 and pairs=0 through the legacy fallback. Retain the raw run and null verdict. Emit no measured comparison metric without a paired result, preserve true measured zeros, and keep all-invalid records and accepted-decision checks intact.

## Notes

Fix is published as scoped draft #446 at 1d9ad279, above #445. The ledger omits absent paired comparisons rather than reading per-arm medians as zero. All 91 recorder/validator tests passed, and 222 existing evidence records validated. Exact full gates and independent follow-up required. Original #353 Review A is published; keep its finding linked through this repair and record the dependency before merge readiness.
