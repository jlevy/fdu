---
type: is
id: is-01m91qp9vz2tmrzh37rxtxr3mp
title: Measure Python parser and projection stages separately against Ruff and CPython
kind: task
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8ykc5py5qfe3eadzp71fzmd
hold: null
hold_until: null
created_at: 2026-12-04T23:54:34.238Z
updated_at: 2026-12-05T23:20:40.134Z
started_at: 2026-12-05T23:20:35.878Z
---
Use the pinned 181 FDU and 269 Metabrowser sources and complete declaration projection. Compare raw Ruff parse overhead to FDU using the same pinned Rust parser and contrast CPython AST parse time as an independent reference. Include identical source preloading and explicit AST destruction boundaries. Time token-based range recovery, projection, worker framing and captured import-graph verification as distinct added costs. Require exact declarations and refusal controls before saving paired baselines on a controlled host.

## Notes

Pre-timing comparison design retained in external scanner-performance-registration/python-compiler-and-lean-position.md. 450 originals and 9,646 fields-qualified on sealed local installed candidate, six graph modes and 344 source caps; separate original CPython raw decision inventory 2,257. Measure same optimized Ruff artifact, CPython pinned 3.12.13, identical preload and AST destruction boundaries. Pair compiler-backed and Ruff-only graph outputs for marginal admission cost, not equal-work claim. Use separate compile-gated equivalent reference, stage boundaries, quiet host and existing ledger. No current controlled samples.
