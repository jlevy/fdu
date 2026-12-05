---
type: is
id: is-01m93phb4e0mdsyc699d16k3v2
title: Verify root evidence against graph fixture completeness
kind: bug
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m93nj81p8grxckhpwe8cw04d
hold: null
hold_until: null
created_at: 2026-12-05T18:12:51.981Z
updated_at: 2026-12-05T18:25:15.787Z
started_at: 2026-12-05T18:25:11.148Z
---
PR #420 Review A2 shows a healthy completeness verdict accepts contradictory root control refusals or a partial root coverage kind. In the two fixed fixtures require expected scan completeness and reconcile the root ignore-control outcomes with the coverage projection before accepting a receipt.

## Notes

Repair published in #447. Exact complete and refused-control archived fixture passes. Conflicting complete+refusal and complete+partial root controls fail without a receipt. Independent review and exact gates running.
