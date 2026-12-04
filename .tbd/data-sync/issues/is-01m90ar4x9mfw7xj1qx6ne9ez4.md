---
type: is
id: is-01m90ar4x9mfw7xj1qx6ne9ez4
title: Verify original bytes before handing a file to a structure parser
kind: task
status: in_progress
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8q1w4q81cxzr1g2532p2ct0
hold: null
hold_until: null
created_at: 2026-12-04T10:49:08.776Z
updated_at: 2026-12-04T11:17:59.570Z
started_at: 2026-12-04T10:52:44.584Z
---
Exercise a private structure input boundary on the existing content reader. Use its verified regular descriptor, bounded unmodified bytes, EOF and before/after metadata checks, explicit refusals, cancellation and the revision commit guard. Keep ordinary reads on the empty path and measure them separately before enabling a producer.

## Notes

Draft #308 at 289d330b passed independent Astra review and hosted standard CI. The private verified reader passed 29 focused tests plus native and Windows-target Clippy. Full replay in the next layer admitted and committed all 1,379 original files before the independent JS/TS/Python comparisons, with zero measured differences. The reader can stage owned results only after a verified read. Graph-side signed identity, resource bounds and publication remain with the production implementation.
