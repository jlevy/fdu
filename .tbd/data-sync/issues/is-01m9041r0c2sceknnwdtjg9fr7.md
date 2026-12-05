---
type: is
id: is-01m9041r0c2sceknnwdtjg9fr7
title: Prove production graph, row and edge equivalence end to end
kind: task
status: in_progress
priority: 1
version: 9
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m9041rg2sx73ekzwac6fx577
  - type: blocks
    target: is-01m9041rzknkemge2y5dqct3e6
parent_id: is-01m9040fcwfyqxw307b68kye3y
child_order_hints:
  - is-01m90ybx595tn5mh15ax6atjdm
  - is-01m91v59k82v6z437agdy6am8e
  - is-01m93vjsm4bb38epe9yff6gan8
hold: null
hold_until: null
created_at: 2026-12-04T08:52:03.210Z
updated_at: 2026-12-05T19:41:02.467Z
started_at: 2026-12-05T19:13:59.190Z
---
Exercise actual graph writer, stable source identity/ownership, explicit unsuccessful resolution outcomes, same-capture rows and export, JSON/JSONL equivalence, and cold/warm/one-file edits across CLI, Rust and Python.

## Notes

Finite packaged runtime replay across native CLI, installed console and Python PreparedGraph passed on a five-file APFS fixture for cold, explicit cache-only, same-byte-length edit and deletion. Both graph encodings validate, and a held Python capture refuses changed source while retaining its rows. The follow-up also proves a Python metric-ready cold scan and warm revalidation retain the same complete normalized graph records and revalidated content tier. Receipt cross-surface-graph-revisions/20261205T192644Z/receipt.json identifies build 52de4d05 with byte-identical production sources at #450 head a7f68c69. Exact-current wheel and registered-original corpus replay, broader supported production edge coverage and downstream opened-root scope remain open.
