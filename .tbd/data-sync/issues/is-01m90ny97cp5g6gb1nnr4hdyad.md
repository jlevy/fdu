---
type: is
id: is-01m90ny97cp5g6gb1nnr4hdyad
title: Qualify Python class base bindings from compiled scope evidence
kind: task
status: closed
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m9041mvsdka6k0gpw8tbg00c
child_order_hints:
  - is-01m90pqh2pp4ky644pwzdbx7pn
hold: null
hold_until: null
review: null
created_at: 2026-12-04T14:04:44.137Z
updated_at: 2026-12-04T14:27:39.437Z
started_at: 2026-12-04T14:09:59.401Z
closed_at: 2026-12-04T14:27:39.435Z
close_reason: "PR #333 e05dc33f passed independently reproduced compiler evidence on 377 files / 832 class bases and all 23 hosted checks. Matching candidate is tracked in fdu-x46c."
resolution: null
duplicate_of: null
---
Establish an independent CPython 3.12 bytecode oracle for simple class base name loads under parameters, whole-function assignments, explicit global and nonlocal declarations, module names, class scopes and PEP 695 annotation scope. Use original byte-position fields and never execute user source. Preserve missing or conflicting instructions and unmodeled expression cases. Exercise the pinned whole-file corpora and connect the resultant scope denominator to production scanner work.
