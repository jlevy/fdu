---
type: is
id: is-01m91qp9dsk1b5pwh6fbcd0zpd
title: Measure stage-equivalent Lean header parsing against the pinned native parser
kind: task
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies: []
parent_id: is-01m8ykc5py5qfe3eadzp71fzmd
created_at: 2026-12-04T23:54:33.784Z
updated_at: 2026-12-04T23:54:33.784Z
---
Register the existing 508 Lean Init/Data sources and 2,782 exact headers. Add an in-process reference using Lean Parser.parseHeader under Lean 4.36.0, with source reads, process startup, rendering and elaboration outside the syntax timer. Give the classifier the same parser-consumed source prefixes only if the variant keeps the complete normalized import and byte anchor projection exact. Otherwise preserve the distinct source boundaries. Record the parser path, complete adapter and any future qualified body workload in separate cells.
