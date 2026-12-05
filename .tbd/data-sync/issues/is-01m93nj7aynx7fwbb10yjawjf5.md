---
type: is
id: is-01m93nj7aynx7fwbb10yjawjf5
title: Finish exact-head reviews across both FDU semantic stacks
kind: task
status: in_progress
priority: 2
version: 14
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m9040fcwfyqxw307b68kye3y
child_order_hints:
  - is-01m93p2s2gjn2d1esxgjtk6tc4
  - is-01m93vygchyb1xa0hftath6gfx
hold: null
hold_until: null
created_at: 2026-12-05T17:55:52.285Z
updated_at: 2026-12-05T20:32:31.787Z
started_at: 2026-12-05T17:58:27.162Z
---
Audit every formal stack #357 draft against repository tbd review requirements. Verify each live head/base, independently reviewed diff, applicable separate correctness/security/performance reviews, included finding or suggestion IDs and marked dispositions, exact hosted workflow outcomes, and guided reference resolution. Initial 88-layer snapshot found formal branch order intact with 86 marked reviews, 72 current head/base marker sets, two drafts without comments or reviews (#420/#424), and 14 with only older markers. Evaluate actual carry-forward evidence before marking any layer reviewed. Retain dated snapshots outside Git and retry independent Astra for gaps.

## Notes

198 linked head/base ancestry pairs verify through #453 at 42bd2136; all 40 upper guided steps and three individual #453 steps resolve; #365 mirrors the stack. #376 exact dedicated performance D approved with no findings. #448 exact local make check and both hosted workflows passed, and C1 has a marked fixed disposition. #449 passed its separate full local gate and hosted review; #374 D1 is marked deferred on its original head with successor and open delivery fdu-a9f3. #451 exact hosted archive, senior, correctness and security are green and fdu-pnqb closed. #452 senior A found two Rust scope gaps and docs drift, fixed locally as e5c1d660. #453 Lean comparator A1/A2 fixes tested locally as b97e70c5. Keep pending review comparisons pinned and refresh guides after moving branches. #450 remains draft for three same-line unresolved composition cases and final exact review.
