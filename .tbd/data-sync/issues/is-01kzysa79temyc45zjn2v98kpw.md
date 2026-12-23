---
type: is
id: is-01kzysa79temyc45zjn2v98kpw
title: Content sidecar load is the layer-3 warm cost on Linux
kind: task
status: in_progress
priority: 1
version: 24
spec_path: docs/project/specs/active/plan-2026-08-09-fdu-end-to-end-performance-testing.md
delegate: unknown
labels:
  - campaign-2
  - macos-agenda
dependencies: []
parent_id: is-01kzy554jjg27mz97mryenftym
child_order_hints:
  - is-01m2w9fjprg6vnzee5686g93j6
  - is-01m31gvrxj2qkm4c256dp7mss5
hold: null
hold_until: null
created_at: 2026-08-14T00:03:55.833Z
updated_at: 2026-12-23T19:02:19.207Z
started_at: 2026-09-19T06:07:37.642Z
---
The content sidecar load costs about 370 ms for 14,542 files, roughly 25 microseconds per file, against about 3 microseconds per record for the metadata snapshot. It dominates every warm content run: with a sidecar hit, all three analysis profiles converge on the same warm floor regardless of how much analysis they avoided. Same class of problem as H78 for the metadata snapshot and probably wants the same answer, a layout usable without rebuilding per-record state. Measured in a virtualized-warm Linux regime; see research-2026-08-13-linux-three-tier-baseline.md.

## Notes

Campaign 3 Tier 2 Phase C Priority 4 (conditional on Phase A fdu-39qp Step A.3 FDU_COUNTERS=1 check in docs/project/guides/performance-tier-2-linux-handoff.md): only pursue layer-3 content sidecar format redesign (H78/H92 class) if sidecar parse+apply still exceeds 10% of Linux warm content wall time after Blocks 4 (H212-H215) and 5 (H216-H219). Do not retry H114, H115, H116, or H121.
