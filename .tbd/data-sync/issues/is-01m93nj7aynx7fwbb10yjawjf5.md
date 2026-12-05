---
type: is
id: is-01m93nj7aynx7fwbb10yjawjf5
title: Finish exact-head reviews across both FDU semantic stacks
kind: task
status: in_progress
priority: 2
version: 6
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
updated_at: 2026-12-05T18:17:37.794Z
started_at: 2026-12-05T17:58:27.162Z
---
Audit every formal stack #357 draft against repository tbd review requirements. Verify each live head/base, independently reviewed diff, applicable separate correctness/security/performance reviews, included finding or suggestion IDs and marked dispositions, exact hosted workflow outcomes, and guided reference resolution. Initial 88-layer snapshot found formal branch order intact with 86 marked reviews, 72 current head/base marker sets, two drafts without comments or reviews (#420/#424), and 14 with only older markers. Evaluate actual carry-forward evidence before marking any layer reviewed. Retain dated snapshots outside Git and retry independent Astra for gaps.

## Notes

Verified 190 branch links including the #354-to-#355 boundary, Git base ancestry and all 52 Metabrowser guide steps at audited heads. Six older unmarked Astra reports #278–283 name the current heads. Formerly empty #420 and #424 now each have Astra senior/correctness/security reports and tracked outstanding findings fdu-n2gs, fdu-nl17 and fdu-092a. #353 review exposed an unpaired-evidence integrity issue, fdu-1dwn. Exact-owned-diff audit of historical pins: unchanged layer deltas #286, #291, #312, #375, #382, #401, #415, #416 qualify for independent carry-forward checks. Changed layer deltas #284, #285, #287, #288, #289, #290, #292, #294, #298, #301, #374, #376, #377, #378, #389, #418, #422 and #436 need fresh scoped review from their live comparison. Retain original findings and disposition evidence. #400’s previously canceled exact CI passed on the authorized rerun.
