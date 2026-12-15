---
type: is
id: is-01m9041rzknkemge2y5dqct3e6
title: Verify and ship the exactness-qualified structure release
kind: task
status: closed
priority: 1
version: 12
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m91ssa0shzszhkmcd0x7rfqv
parent_id: is-01m9040fcwfyqxw307b68kye3y
child_order_hints:
  - is-01m9czm50304y2vzzfhhsv72fx
  - is-01m9j8wz5tkw5emzzw3ry6csa7
  - is-01m9j8x1b4vrvqpx36m2mtw0j8
  - is-01m9j8x29nkmn89bhaxn94fcvg
  - is-01m9j8x30sr2ae3httcj2m111a
  - is-01m9j8x3t9m2n5prfxvs8bb7k9
  - is-01m9j8x4mg1v3d02z66a7mrnzp
review: null
created_at: 2026-12-04T08:52:04.210Z
updated_at: 2026-12-15T23:30:32.336Z
closed_at: 2026-12-15T23:30:32.336Z
close_reason: "Published fdu 0.8.0 end to end. Release COMMIT=d580ec93c9fa81cc705735321f45ef3ebf95540f (tree 3d12386817d5d035a7b9cc26f348082b48ca708c), annotated tag v0.8.0 (72720b5b49a3432dc5858a18a486ee572870214b). Rehearsal run https://github.com/jlevy/fdu/actions/runs/49327099144; publishing run https://github.com/jlevy/fdu/actions/runs/49671244698 (Publish to crates.io and PyPI + Announce on GitHub succeeded). GitHub release https://github.com/jlevy/fdu/releases/tag/v0.8.0 verified live with all 12 assets (11 release/evidence files + reused fdu-demo.mp4 attached via make release-demo). Stability pass 15/15 recorded via PR #495 (016c41dde9a117eb3c42fe206cf7f6208f22c580). make release-published confirmed crates.io (fdu-core 0.8.0, fdu 0.8.0) and PyPI (fdu 0.8.0) identical; make release-announced confirmed GitHub release (12/12 assets), docs.rs (fdu-core + fdu built), and fresh uvx fdu@0.8.0 / fdu@latest. Installed official PyPI wheel locally and verified fdu --install-skill. Cleaned up origin/release/v0.8.0 via make release-cleanup."
resolution: null
duplicate_of: null
---
Require all five language lanes and production graph evidence, independent review, passed full release stability and reference parity on immutable artifacts. Confirm the actual release identity and publication under the repository release policy, then smoke-test installed artifacts.

## Notes

2026-12-15: Refreshed fdu 0.8.0 release candidate ready for maintainer testing (Steps 1-5 complete; stopped before Step 6 Tag / Step 7 Demo / Step 8 Publish). Release COMMIT=d580ec93c9fa81cc705735321f45ef3ebf95540f (PR #494 merge on main, tree 3d12386817d5d035a7b9cc26f348082b48ca708c), pinned on origin/release/v0.8.0, CI green (https://github.com/jlevy/fdu/actions/runs/49326818079), rehearsed in https://github.com/jlevy/fdu/actions/runs/49327099144 (all 8 artifacts verified in /Volumes/spud-ext3/agent-scratch/fdu-exact-parity-01a234c4/release-0.8.0-r2/rehearsal/files). Full 15/15 stability pass passed against verified arm64 rehearsal wheel and recorded on main via PR #495 (016c41dde9a117eb3c42fe206cf7f6208f22c580). Verified arm64 wheel installed locally to /Users/levy/.local/bin/fdu and tested end to end across CLI and Python.
