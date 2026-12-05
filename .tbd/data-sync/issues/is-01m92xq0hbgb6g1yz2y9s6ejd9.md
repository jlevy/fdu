---
type: is
id: is-01m92xq0hbgb6g1yz2y9s6ejd9
title: Bind complete per-file TypeScript audit projections to the original receipt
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
created_at: 2026-12-05T10:59:03.336Z
updated_at: 2026-12-05T11:39:33.716Z
started_at: 2026-12-05T11:01:40.852Z
closed_at: 2026-12-05T11:39:33.716Z
close_reason: "Verified exact #440 commit 2f57bbc2fe37b8c07928e4ebb33d8eb1e95e6efc with full local make check, 23 applicable hosted checks, and independent Astra follow-up D."
resolution: null
duplicate_of: null
---
PR #440 Review C2 at 6566f790. Reject removal or changes of the same record from all peer projections, even if their census claims are equal. Pin normalized complete observations for each original and keep all 16 paths plus the strict 409 scope. https://github.com/jlevy/fdu/pull/440#issuecomment-7436837660

## Notes

Committed 2f57bbc2 on draft #440. Per-original canonical observation digests bind all three exact projections, counts and diagnostic facts. 23 changed-observation controls and two inventory refusals passed, and codeframe-only formatting variation passes.
