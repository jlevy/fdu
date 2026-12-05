---
type: is
id: is-01m9041r0c2sceknnwdtjg9fr7
title: Prove production graph, row and edge equivalence end to end
kind: task
status: in_progress
priority: 1
version: 7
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
hold: null
hold_until: null
created_at: 2026-12-04T08:52:03.210Z
updated_at: 2026-12-05T19:14:03.271Z
started_at: 2026-12-05T19:13:59.190Z
---
Exercise actual graph writer, stable source identity/ownership, explicit unsuccessful resolution outcomes, same-capture rows and export, JSON/JSONL equivalence, and cold/warm/one-file edits across CLI, Rust and Python.

## Notes

Finite production-surface replay passed on a five-file APFS fixture across native CLI, the installed smoke-package console script, and the Python PreparedGraph API. All three agree on full graph records and file sizes for cold, explicit cache-only, same-byte-length edit and deletion captures. Both graph encodings validate. A held Python capture refuses the changed source and retains its original rows. Repeated metadata one-shots cold-scan by design, so the cache-only phase explicitly uses stale_ok. The receipt names the build revision 52de4d05 and confirms identical product-source inputs at #448 head 755aec2e. See cross-surface-graph-revisions/20261205T191230Z/receipt.json. This tests the packaged runtime and public declarations, leaving exact-current wheel with registered original corpora, metric-ready warm revalidation, production edge coverage and downstream opened-root acceptance open.
