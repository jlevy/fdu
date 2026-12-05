---
type: is
id: is-01m92xdp5n6648f8c33xhrhycm
title: Replay sealed benchmark observations and verify derived statistics
kind: task
status: in_progress
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m92q45b2jm26yjbt08ra78sm
hold: null
hold_until: null
created_at: 2026-12-05T10:53:57.812Z
updated_at: 2026-12-05T17:43:42.950Z
started_at: 2026-12-05T11:49:20.883Z
---
Validate the private observation manifest, original artifact identities, full setup and timed sequence, native rusage conversion and censoring, normalized stdout/stderr, and recomputed per-pair statistics without executing receipt commands. The scratch verifier passes 18 tests and the original eight-observation end-to-end capture. Keep workload semantics, host eligibility, stage budgets and ledger admission separately verifiable; structural replay alone does not establish claim grade.

## Notes

Implemented immutable-input replay and safe read-only descriptor validation in the isolated replay branch above #443. Integrated benchmark suite passed 627 tests with five skips and the atomic and Markdown gates passed. The fresh anchored writer receipt replayed eight invocations, 16 blobs, and both binaries. The audit schema accepts additive metadata and rejects missing counts or unsupported performance claims. Full exact-head gate and independent review still required for the new draft.
