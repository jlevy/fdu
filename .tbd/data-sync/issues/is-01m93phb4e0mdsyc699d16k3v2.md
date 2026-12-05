---
type: is
id: is-01m93phb4e0mdsyc699d16k3v2
title: Verify root evidence against graph fixture completeness
kind: bug
status: closed
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m93nj81p8grxckhpwe8cw04d
hold: null
hold_until: null
review: null
created_at: 2026-12-05T18:12:51.981Z
updated_at: 2026-12-05T19:22:58.849Z
started_at: 2026-12-05T18:25:11.148Z
closed_at: 2026-12-05T19:22:58.849Z
close_reason: "Implemented and verified on exact #447 at 0ba089fc, including full local and hosted gates. Lower #420 and #424 landing dependencies remain open in fdu-58td and fdu-cahv."
resolution: null
duplicate_of: null
---
PR #420 Review A2 shows a healthy completeness verdict accepts contradictory root control refusals or a partial root coverage kind. In the two fixed fixtures require expected scan completeness and reconcile the root ignore-control outcomes with the coverage projection before accepting a receipt.

## Notes

Repair published in #447. Exact complete and refused-control archived fixture passes. Conflicting complete+refusal and complete+partial root controls fail without a receipt. Independent review and exact gates running.
