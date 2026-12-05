---
type: is
id: is-01m93nj7aynx7fwbb10yjawjf5
title: Finish exact-head reviews across both FDU semantic stacks
kind: task
status: in_progress
priority: 2
version: 4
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
updated_at: 2026-12-05T18:04:54.735Z
started_at: 2026-12-05T17:58:27.162Z
---
Audit every formal stack #357 draft against repository tbd review requirements. Verify each live head/base, independently reviewed diff, applicable separate correctness/security/performance reviews, included finding or suggestion IDs and marked dispositions, exact hosted workflow outcomes, and guided reference resolution. Initial 88-layer snapshot found formal branch order intact with 86 marked reviews, 72 current head/base marker sets, two drafts without comments or reviews (#420/#424), and 14 with only older markers. Evaluate actual carry-forward evidence before marking any layer reviewed. Retain dated snapshots outside Git and retry independent Astra for gaps.

## Notes

Formal stack #240 has 100 branches and ends at #354. Formal stack #357 extends that branch and now has 90 drafts through #445. Both official branch orders are intact. Snapshot on #240 reports seven open PRs with no marked review (#278–283, #353), 13 with earlier-head-only markers, and all 100 CI rollups successful. Snapshot through #443 in #357 reports two earlier drafts with no reviews (#420, #424) and 14 with earlier-head-only markers including #443. #444 and #445 are new, with dedicated review still in progress or pending. A missing marker or disposition match is an audit lead. Inspect substantive retained reviews and actual run results before classifying them. Astra #442 dedicated C/D completed, and independent #420, #424, #443 and #444 reviews are running.
