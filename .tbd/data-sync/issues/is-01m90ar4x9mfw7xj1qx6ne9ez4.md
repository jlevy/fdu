---
type: is
id: is-01m90ar4x9mfw7xj1qx6ne9ez4
title: Verify original bytes before handing a file to a structure parser
kind: task
status: open
priority: 1
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies: []
parent_id: is-01m8q1w4q81cxzr1g2532p2ct0
created_at: 2026-12-04T10:49:08.776Z
updated_at: 2026-12-04T10:49:08.776Z
---
Exercise a private structure input boundary on the existing content reader. Use its verified regular descriptor, bounded unmodified bytes, EOF and before/after metadata checks, explicit refusals, cancellation and the revision commit guard. Keep ordinary reads on the empty path and measure them separately before enabling a producer.
