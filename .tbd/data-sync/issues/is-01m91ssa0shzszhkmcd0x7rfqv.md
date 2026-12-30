---
type: is
id: is-01m91ssa0shzszhkmcd0x7rfqv
title: Prepare the Metabrowser handoff for the qualified FDU graph
kind: task
status: open
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-08-25-fdu-opened-root-inventory-engine.md
labels:
  - structure
dependencies: []
parent_id: is-01kzg4d32s8s6g47686dpk8ddk
created_at: 2026-12-05T00:31:09.849Z
updated_at: 2026-12-30T15:54:20.451Z
---
Metabrowser #1009 already merged at ba1e13d0 and provides the existing provider conformance seam. After the FDU graph release is verified, assemble the public fdu.graph/1 and fdu.report/14 contracts as applicable, captured-file key and coverage meaning, stable source ranges, and one complete mixed-language JSON Lines fixture with JSON equivalence. Include exact corpus and controlled performance receipts. Qualify the downstream adapter against installed FDU rather than private Rust probes. Keep the draft Python authored link annotations private until the public schema has been reviewed.

## Notes

2026-12-30: Blocker fdu-o1vs closed with fdu 0.8.0 (and 0.8.1 parallel graph extraction shipped). Ready to prepare the fdu.graph/1 + fdu.report/14 handoff against installed v0.8.1, noting #516 Track B (fdu-x6ls filtered graph export, fdu-61hn structure sidecar cache, fdu-fydz Python streaming) as the planned follow-ups.
