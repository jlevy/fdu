---
type: is
id: is-01m93x9s3ycp1t0zdgsxs6kpvr
title: "PR #452 A3: Update the Rust extraction evidence and coverage tables"
kind: task
status: closed
priority: 3
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m93v505j8wwssf333jpv9f4g
hold: null
hold_until: null
review: null
created_at: 2026-12-05T20:11:04.189Z
updated_at: 2026-12-05T22:32:49.628Z
started_at: 2026-12-05T20:12:06.220Z
closed_at: 2026-12-05T22:32:49.628Z
close_reason: "Fixed and independently verified at #452 live 6805a991 with full make check and hosted CI. Marked owner A/C dispositions 7446771498 and 7446771954. Associated pre-RHS fdu-d7gm remains open."
resolution: null
duplicate_of: null
---
The Rust summary and remaining coverage table omit the new non-associated alias projection even though the dedicated subsection is current. Reconcile both with the 149-file, 39-alias evidence and preserve unqualified Rust categories. Exact independent review https://github.com/jlevy/fdu/pull/452#issuecomment-7444578570.
