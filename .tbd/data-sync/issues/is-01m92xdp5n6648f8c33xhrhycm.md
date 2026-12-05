---
type: is
id: is-01m92xdp5n6648f8c33xhrhycm
title: Replay sealed benchmark observations and verify derived statistics
kind: task
status: closed
priority: 1
version: 8
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m92q45b2jm26yjbt08ra78sm
child_order_hints:
  - is-01m93nzrjhv84dgvgs9k2vz7vy
  - is-01m93nzs2h0q7bpawhfafcb33b
  - is-01m93p2sjdkf3rb92th1xpx3h2
hold: null
hold_until: null
review: null
created_at: 2026-12-05T10:53:57.812Z
updated_at: 2026-12-05T18:40:06.980Z
started_at: 2026-12-05T11:49:20.883Z
closed_at: 2026-12-05T18:40:06.980Z
close_reason: "Scoped replay and review fixes complete in FDU #444 at daf1d7ae. Full local make check and 21 applicable hosted checks passed with two expected skips. Independent E/D approved the exact head, and marked owner dispositions are posted. Controlled timing and broader measurement qualification are tracked separately."
resolution: null
duplicate_of: null
---
Validate the private observation manifest, original artifact identities, full setup and timed sequence, native rusage conversion and censoring, normalized stdout/stderr, and recomputed per-pair statistics without executing receipt commands. The scratch verifier passes 18 tests and the original eight-observation end-to-end capture. Keep workload semantics, host eligibility, stage budgets and ledger admission separately verifiable; structural replay alone does not establish claim grade.

## Notes

Published as draft #444 at 92fdbd1a, formally above #443. The integrated benchmark suite passed 627 tests with five skips and the atomic and Markdown checks. The fresh anchored writer replayed eight invocations, 16 blobs and both executables. The audit schema validates required facts and allows additive metadata. Exact full/hosted gates and Astra independent reviews are active.
