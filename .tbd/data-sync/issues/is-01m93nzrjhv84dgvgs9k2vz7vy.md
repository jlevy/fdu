---
type: is
id: is-01m93nzrjhv84dgvgs9k2vz7vy
title: Require and recompute benchmark code totals summaries
kind: bug
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m92xdp5n6648f8c33xhrhycm
hold: null
hold_until: null
created_at: 2026-12-05T18:03:15.920Z
updated_at: 2026-12-05T18:07:06.487Z
started_at: 2026-12-05T18:07:06.486Z
---
Astra #444 Review A1 demonstrated that removing the code-mismatch field bypasses the known code tool summary check; both modern summary fields can also be omitted. Require the paired fields when the anchor is a known code contract and verify both whenever either is present. Keep additive metadata support and reject altered published totals.
