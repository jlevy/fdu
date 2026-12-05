---
type: is
id: is-01m9413wm3zqg25k5rzc1hhr2c
title: Qualify supervised Rust connection to the private CPython admission endpoint
kind: task
status: closed
priority: 2
version: 7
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
review: null
created_at: 2026-12-05T21:17:45.474Z
updated_at: 2026-12-05T23:57:29.589Z
started_at: 2026-12-05T21:34:49.932Z
closed_at: 2026-12-05T23:57:29.588Z
close_reason: "Private supervisor and portable exact original replay qualified on #457 and #463. Pinned raw 2,257 originals and 41,178,814 bytes match direct CPython with 2,240 accepts and 17 refusals, and the recorded encoding outcomes remain distinct. Exact local and hosted checks and independent reviews passed. Installed provider and timing continue on their own issues."
resolution: null
duplicate_of: null
---
Connect the standalone, pinned CPython compile-only endpoint to a private Rust QA client using the existing direct-child WorkerProcess. Select an explicit absolute trusted runtime, clear environment, require the exact hello, frame the request over original bytes with checked length and ID, enforce the smaller reply cap at read time, and validate typed accepted/refused/unavailable replies plus matching source size and ID. Retain crash, timeout, incoherent reply, restart and no-publication controls. Keep the existing declaration-worker limit, explicit graph/default execution behavior, encoding eligibility, and unavailability reporting separate. Evaluate Rust digest verification and trusted runtime proof before public selection; do not add unreviewed always-on dependencies.

## Notes

Published draft #457 c44440306fd87609f49c89edc43dbb0a01adced3 over #456 9eb789ce. Rust QA client reuses direct-child transport with a 512-byte preallocation limit and checks isolated runtime, ID, size and typed reply. Three pinned Rust controls and scoped Clippy passed. Independent review and original-file replay through the compiled Rust supervisor assigned. QA digest is not runtime authentication; no production provider wiring or controlled timing claim.

2026-12-05 23:36 UTC. Portable replay is formally stacked as draft #463 at aee407adc50cf6bfb5a6acf2e07266f49832c06d over #462, tree e3ed2aa854d48311b6909bcc0e98721d8e497989. Local make check exited 0 and 22 cumulative guided anchors verified live. The replay matched 2,257 original files and 41,178,814 bytes. Independent exact A/B/C and hosted gates remain in progress.
