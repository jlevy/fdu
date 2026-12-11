---
type: is
id: is-01m9041rzknkemge2y5dqct3e6
title: Verify and ship the exactness-qualified structure release
kind: task
status: open
priority: 1
version: 10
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
created_at: 2026-12-04T08:52:04.210Z
updated_at: 2026-12-11T10:03:14.955Z
---
Require all five language lanes and production graph evidence, independent review, passed full release stability and reference parity on immutable artifacts. Confirm the actual release identity and publication under the repository release policy, then smoke-test installed artifacts.

## Notes

2026-12-09: fdu 0.8.0 release candidate ready for maintainer testing (Steps 1-5 complete; stopped before Step 6 Tag / Step 7 Demo / Step 8 Publish). Release COMMIT=3ed49dde74a8444448f5317c6b2afc9c9050ea80 (PR #490, tree dd989883aa5140222349a070b3a15301e9c53288), pinned on release/v0.8.0, rehearsed in https://github.com/jlevy/fdu/actions/runs/48280518101 (all 8 artifacts verified in /Volumes/spud-ext3/agent-scratch/fdu-exact-parity-01a234c4/release-0.8.0/rehearsal/files). Full 15/15 stability pass passed against rehearsal wheel and recorded on main via PR #491 (517576d2b).
