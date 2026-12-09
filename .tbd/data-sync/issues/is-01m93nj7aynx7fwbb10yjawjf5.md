---
type: is
id: is-01m93nj7aynx7fwbb10yjawjf5
title: Finish exact-head reviews across the three FDU semantic stacks
kind: task
status: in_progress
priority: 2
version: 39
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m9040fcwfyqxw307b68kye3y
child_order_hints:
  - is-01m93p2s2gjn2d1esxgjtk6tc4
  - is-01m93vygchyb1xa0hftath6gfx
  - is-01m9474ppgn04r39pxdhaxfefx
  - is-01m96b31sjyra93k7ex2afzr1r
  - is-01m96b32y9nbc9fvkny0cc5rwf
  - is-01m96b34fxg84qzrsqw92j16hn
  - is-01m96cg9j79hqgq5n3swxk67mz
  - is-01m98sjbm141yqfyg8bzw4kx2g
  - is-01m98sjdcsy837swrxtsmrh5v3
  - is-01m98sjez11kvkth8az9eta46y
  - is-01m98tj67mb389zrq6fcktjs10
  - is-01m98tms385af4cve9zcxprvsj
  - is-01m98tmswtt3ja65r7zs1033ss
  - is-01m98tmty6jwy0f8nybgr03j05
  - is-01m98yt5tztxyd6wj630fe79wg
  - is-01m98yt6trs9p4qf1g5hrgcewc
hold: null
hold_until: null
created_at: 2026-12-05T17:55:52.285Z
updated_at: 2026-12-09T02:23:28.243Z
started_at: 2026-12-05T17:58:27.162Z
---
Audit every formal stack #357 draft against repository tbd review requirements. Verify each live head/base, independently reviewed diff, applicable separate correctness/security/performance reviews, included finding or suggestion IDs and marked dispositions, exact hosted workflow outcomes, and guided reference resolution. Initial 88-layer snapshot found formal branch order intact with 86 marked reviews, 72 current head/base marker sets, two drafts without comments or reviews (#420/#424), and 14 with only older markers. Evaluate actual carry-forward evidence before marking any layer reviewed. Retain dated snapshots outside Git and retry independent Astra for gaps.

## Notes

2026-12-08: Completed holistic product/usability/misfeature/cache-upgrade audit + adversarial systems/security/merge audit + production panic/unsafe/OOM sweep across origin/main..#488. All 5 newly found issues (fdu-5tkc, fdu-zu5t, fdu-hy12, fdu-l65t, fdu-uo5m) fixed, independently reviewed (Reviews A/B/C/D, 0/54,020 real-nopt bypasses), CI-verified (25/25), and closed in PR #488 (d7bf8d991). All 232/232 PRs are ready for review.
