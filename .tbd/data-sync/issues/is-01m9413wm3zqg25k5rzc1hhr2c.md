---
type: is
id: is-01m9413wm3zqg25k5rzc1hhr2c
title: Qualify supervised Rust connection to the private CPython admission endpoint
kind: task
status: in_progress
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01m944s12g2nqk1hgd4pnffd1r
parent_id: is-01m92wz91v7g6vq2kkxfbe5gfp
child_order_hints:
  - is-01m945rry1de624n8a9j7wghsv
hold: null
hold_until: null
created_at: 2026-12-05T21:17:45.474Z
updated_at: 2026-12-05T22:39:04.128Z
started_at: 2026-12-05T21:34:49.932Z
---
Connect the standalone, pinned CPython compile-only endpoint to a private Rust QA client using the existing direct-child WorkerProcess. Select an explicit absolute trusted runtime, clear environment, require the exact hello, frame the request over original bytes with checked length and ID, enforce the smaller reply cap at read time, and validate typed accepted/refused/unavailable replies plus matching source size and ID. Retain crash, timeout, incoherent reply, restart and no-publication controls. Keep the existing declaration-worker limit, explicit graph/default execution behavior, encoding eligibility, and unavailability reporting separate. Evaluate Rust digest verification and trusted runtime proof before public selection; do not add unreviewed always-on dependencies.

## Notes

Published draft #457 c44440306fd87609f49c89edc43dbb0a01adced3 over #456 9eb789ce. Rust QA client reuses direct-child transport with a 512-byte preallocation limit and checks isolated runtime, ID, size and typed reply. Three pinned Rust controls and scoped Clippy passed. Independent review and original-file replay through the compiled Rust supervisor assigned. QA digest is not runtime authentication; no production provider wiring or controlled timing claim.
