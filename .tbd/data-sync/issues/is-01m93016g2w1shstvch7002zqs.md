---
type: is
id: is-01m93016g2w1shstvch7002zqs
title: Require a private regular file for duplicate benchmark output
kind: bug
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m92tra0e48smsvfrrpqaxw5j
hold: null
hold_until: null
review: null
created_at: 2026-12-05T11:39:34.273Z
updated_at: 2026-12-05T17:47:09.702Z
started_at: 2026-12-05T11:40:14.028Z
closed_at: 2026-12-05T17:47:09.702Z
close_reason: "All four findings were independently verified and given marked fixed dispositions on PR #441 at db10c7ed. Full local make check and all 23 applicable hosted checks passed."
resolution: null
duplicate_of: null
---
Astra correctness review E1 on PR #441 requests that content-addressed retained output be an opened, nonblocking, private regular file before reading compressed bytes.
