---
type: is
id: is-01m93nj7aynx7fwbb10yjawjf5
title: Finish exact-head reviews across both FDU semantic stacks
kind: task
status: in_progress
priority: 2
version: 7
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m9040fcwfyqxw307b68kye3y
child_order_hints:
  - is-01m93p2s2gjn2d1esxgjtk6tc4
hold: null
hold_until: null
created_at: 2026-12-05T17:55:52.285Z
updated_at: 2026-12-05T18:35:39.859Z
started_at: 2026-12-05T17:58:27.162Z
---
Audit every formal stack #357 draft against repository tbd review requirements. Verify each live head/base, independently reviewed diff, applicable separate correctness/security/performance reviews, included finding or suggestion IDs and marked dispositions, exact hosted workflow outcomes, and guided reference resolution. Initial 88-layer snapshot found formal branch order intact with 86 marked reviews, 72 current head/base marker sets, two drafts without comments or reviews (#420/#424), and 14 with only older markers. Evaluate actual carry-forward evidence before marking any layer reviewed. Retain dated snapshots outside Git and retry independent Astra for gaps.

## Notes

The corrected v2 census recognizes tbd follow-up-for attributes and validates full SHA pins. Across all 192 formal branch links (52 Metabrowser guide steps), 21 layers had only previous marked reviews at the v2 snapshot. Eight carry-forward candidates have identical owned deltas: #286, #291, #312, #375, #382, #401, #415, #416. Thirteen had changed owned deltas: #285, #287, #288, #289, #290, #374, #376, #377, #378, #389, #418, #422, #436. #285 now has exact B approval after validating the LF attribute and fixture bytes. #284 already had exact B, which the first script missed. Six #278–283 have unmarked independent comments naming live heads. The v2 census and changed file lists are in guided-stack-review-audit. Continue live audits and reconcile review findings independently. #400 exact CI passed on attempt 2. #353 A1, #420 A1/A2, and #424 A1 have repairs in #446/#447 and remain open at the original PRs until explicitly linked and dispositioned.
