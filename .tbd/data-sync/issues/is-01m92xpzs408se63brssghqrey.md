---
type: is
id: is-01m92xpzs408se63brssghqrey
title: Reject incomplete and substituted TypeScript audit refusal evidence
kind: bug
status: closed
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m92vdas4z3pq7zpqqad1wsq1
hold: null
hold_until: null
review: null
created_at: 2026-12-05T10:59:02.556Z
updated_at: 2026-12-05T11:39:33.708Z
started_at: 2026-12-05T11:01:40.505Z
closed_at: 2026-12-05T11:39:33.708Z
close_reason: "Verified exact #440 commit 2f57bbc2fe37b8c07928e4ebb33d8eb1e95e6efc with full local make check, 23 applicable hosted checks, and independent Astra follow-up D."
resolution: null
duplicate_of: null
---
PR #440 Review C1 at 6566f790. Require the pinned refusal observations for the known-disagreement and joint-refusal rows. Capture semantic diagnostics, test missing and malformed peer evidence, and reject an exit-2 operational error masquerading as expected syntax refusal. https://github.com/jlevy/fdu/pull/440#issuecomment-7436837660

## Notes

Committed 2f57bbc2 on draft #440. All 16 originals replayed; full CLI simulated operational exit 2 now returns audit_changed and exit 1. Preserved raw original and failure receipts. Exact-head full and hosted checks and independent follow-up pending.
