---
type: is
id: is-01m924nzxf878fbw2rxkm4mm6a
title: Record qualified native frontend comparisons in the FDU performance loop
kind: task
status: in_progress
priority: 2
version: 12
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels:
  - performance
dependencies: []
parent_id: is-01m8ykc5py5qfe3eadzp71fzmd
child_order_hints:
  - is-01m92732gbafm97e93hndx0etn
  - is-01m929j8pzrw0bjtw1nnfp6e10
  - is-01m929j9cwjqc95jzc1kp7dd46
  - is-01m929ja1qez3bcyr38rc4sc4r
  - is-01m92aadv64f3z0c2n69cfbcqh
  - is-01m92aaek2fpsvkem0eh897k12
  - is-01m92aaf9ta3d9frb3q8j55x55
  - is-01m92adhkrd63d81z7m0a90qvk
hold: null
hold_until: null
created_at: 2026-12-05T03:41:35.534Z
updated_at: 2026-12-05T05:21:50.199Z
started_at: 2026-12-05T03:52:07.770Z
---
Extend the standard experiment recorder and published evidence to accept a typed native frontend component workload. Verify the exact probe build, both qualification receipts, ordered source and result digests, controlled host and paired sample boundaries. Preserve whole-child resource scope and censored RSS, derive results from raw pairs, and retain valid and inconclusive component measurements. Keep legacy tree artifacts and the production ordinary-request noninferiority guard intact. Register component budgets before controlled confirmatory runs.

## Notes

Astra design review recommends a separate NativeComponentExperiment/v1 soft-schema contract in the standard experiment corpus and perf-record command. Reuse existing paired statistics and raw artifact storage. Keep tree subjects, engine-only timeline anchors, per-entry costs, and the production +3% guard unchanged. Bind an exact native build receipt at collection time with probe digest/size, source tree and revision, Cargo.lock, toolchain, target, profile, build features and reproducible command. Archive both independent qualification receipts and the raw run. Replay exact workload identities, schedule, invalidation and interval statistics. Preserve missing intervals for insufficient pairs and retain inconclusive cells. Render component results in a separate evidence section with whole-child scope. #407 supplies the exploratory collector and its runbook. The standard record adapter, validation and generated view tests remain open.

#409 e5ac0a61 wraps one locked Cargo build with exact probe bytes, explicit target, toolchain, source/lock identity and observed profile. Review A1 Cargo debug-info validation repaired and independently verified, with 9 source-only tests. Exact native build step passed; final provenance artifact remains pending. #412 d96c1e08 pins the unsigned receipt against actual executable SHA and size before observing the host and checks identity during every sample. 23 focused local tests and current guided review. The raw replay validator is in progress, followed by the first-class standard ledger adapter and measured runs.
