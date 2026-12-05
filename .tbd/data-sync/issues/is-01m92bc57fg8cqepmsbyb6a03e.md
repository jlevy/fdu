---
type: is
id: is-01m92bc57fg8cqepmsbyb6a03e
title: Replay prepared metadata graph outputs against the independent wire schemas
kind: task
status: in_progress
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels:
  - structure
dependencies: []
parent_id: is-01m92a7q0n4gh6tb1kryjgrsbz
child_order_hints:
  - is-01m92c8m1xrx8s6azv4hdbdy68
  - is-01m93pme30207b4maxf5atpx3j
hold: null
hold_until: null
created_at: 2026-12-05T05:38:33.326Z
updated_at: 2026-12-05T18:14:33.310Z
started_at: 2026-12-05T05:39:53.344Z
---
Retain the byte-for-byte public Rust metadata graph document and stream from one prepared capture. Verify both soft-schema roots, cross-record integrity, canonical graph and report keys, inventory/provenance scope, and exact outcomes across complete and partial fixture captures using an independent Python replay. Treat only the documented generation timestamp as observational.
