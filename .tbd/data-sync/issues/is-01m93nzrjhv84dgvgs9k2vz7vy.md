---
type: is
id: is-01m93nzrjhv84dgvgs9k2vz7vy
title: Require and recompute benchmark code totals summaries
kind: bug
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m92xdp5n6648f8c33xhrhycm
hold: null
hold_until: null
review: null
created_at: 2026-12-05T18:03:15.920Z
updated_at: 2026-12-05T18:40:06.942Z
started_at: 2026-12-05T18:07:06.486Z
closed_at: 2026-12-05T18:40:06.940Z
close_reason: "Scoped replay and review fixes complete in FDU #444 at daf1d7ae. Full local make check and 21 applicable hosted checks passed with two expected skips. Independent E/D approved the exact head, and marked owner dispositions are posted. Controlled timing and broader measurement qualification are tracked separately."
resolution: null
duplicate_of: null
---
Astra #444 Review A1 demonstrated that removing the code-mismatch field bypasses the known code tool summary check; both modern summary fields can also be omitted. Require the paired fields when the anchor is a known code contract and verify both whenever either is present. Keep additive metadata support and reject altered published totals.
