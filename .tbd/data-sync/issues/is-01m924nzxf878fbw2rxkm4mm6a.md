---
type: is
id: is-01m924nzxf878fbw2rxkm4mm6a
title: Record qualified native frontend comparisons in the FDU performance loop
kind: task
status: in_progress
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels:
  - performance
dependencies: []
parent_id: is-01m8ykc5py5qfe3eadzp71fzmd
child_order_hints:
  - is-01m92732gbafm97e93hndx0etn
hold: null
hold_until: null
created_at: 2026-12-05T03:41:35.534Z
updated_at: 2026-12-05T04:23:41.316Z
started_at: 2026-12-05T03:52:07.770Z
---
Extend the standard experiment recorder and published evidence to accept a typed native frontend component workload. Verify the exact probe build, both qualification receipts, ordered source and result digests, controlled host and paired sample boundaries. Preserve whole-child resource scope and censored RSS, derive results from raw pairs, and retain valid and inconclusive component measurements. Keep legacy tree artifacts and the production ordinary-request noninferiority guard intact. Register component budgets before controlled confirmatory runs.

## Notes

Astra design review recommends a separate NativeComponentExperiment/v1 soft-schema contract in the standard experiment corpus and perf-record command. Reuse existing paired statistics and raw artifact storage. Keep tree subjects, engine-only timeline anchors, per-entry costs, and the production +3% guard unchanged. Bind an exact native build receipt at collection time with probe digest/size, source tree and revision, Cargo.lock, toolchain, target, profile, build features and reproducible command. Archive both independent qualification receipts and the raw run. Replay exact workload identities, schedule, invalidation and interval statistics. Preserve missing intervals for insufficient pairs and retain inconclusive cells. Render component results in a separate evidence section with whole-child scope. #407 supplies the exploratory collector and its runbook. The standard record adapter, validation and generated view tests remain open.
