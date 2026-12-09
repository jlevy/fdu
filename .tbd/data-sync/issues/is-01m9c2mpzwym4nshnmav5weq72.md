---
type: is
id: is-01m9c2mpzwym4nshnmav5weq72
title: Fix empty quotes in invalid --type-mix refusal message on non-directory views
kind: bug
status: closed
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041r0c2sceknnwdtjg9fr7
review: null
created_at: 2026-12-09T00:18:20.795Z
updated_at: 2026-12-09T02:23:04.116Z
closed_at: 2026-12-09T02:23:04.116Z
close_reason: "Resolved on Stack #458 in PR #488 (d7bf8d991): formatted actual requested Bound (all or count) instead of empty quotes in invalid --type-mix / type_mix refusal messages across Rust and Python; 25/25 hosted CI green."
resolution: null
duplicate_of: null
---
In crates/fdu-core/src/query/query_request.rs:1480-1488, passing --type-mix=2 --view=summary (or Selection(type_mix=2) with View.SUMMARY in Python) prints empty quotes: invalid --type-mix "": requires a view with directory rows: list, files, or tree. Format the actual bound (all or count) instead of an empty string and add regression tests.
