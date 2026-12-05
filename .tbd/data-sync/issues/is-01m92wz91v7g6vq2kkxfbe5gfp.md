---
type: is
id: is-01m92wz91v7g6vq2kkxfbe5gfp
title: Qualify compiler binding checks around written Python aliases
kind: task
status: in_progress
priority: 1
version: 9
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m92rwkq53srwzvpnt8t5azst
child_order_hints:
  - is-01m93ywgrv7tvt1px4ae30xfn0
  - is-01m93znfz8hsn82ftd8hkw1fgc
  - is-01m9413wm3zqg25k5rzc1hhr2c
  - is-01m944s12g2nqk1hgd4pnffd1r
  - is-01m944s5kgemqbr10a803t5bth
hold: null
hold_until: null
created_at: 2026-12-05T10:46:05.625Z
updated_at: 2026-12-05T22:21:48.526Z
started_at: 2026-12-05T11:57:58.920Z
---
Follow the isolated async/annotation admission and future-directive fixes. Independent controls still reproduce CPython refusals where the candidate admits comprehension iteration-variable rebinding inside a nested lambda, an assignment to __debug__, duplicate lambda parameters, and module-level return elsewhere in the source. Keep exact whole-file admission distinct from written alias facts. Evaluate the pinned Ruff semantic syntax checker and CPython symtable as reusable paths, and replay the full retained populations without hiding mismatch rows.

## Notes

Tentative direction: qualify a separately selected persistent CPython 3.12.13 compile-only worker as the whole-file admission authority while preserving independent Ruff extraction and default-path performance. On 40 targeted controls, AST-only misses 25 of 26 compiler refusals, symtable misses 14, and the current native projection misses 24. Ruff exposes semantic checks through an 18-method context that requires scope and traversal recreation. The prototype agrees with direct compile on 2,830 retained sources, with all 14 failure controls unavailable and no admission record. Exploratory medians across 2,257 warm originals: 4.64 s direct compile, 6.15 s persistent compile plus verified transport, and 0.59 s transport-only. Keep the existing source encoding boundary. Measure ordinary paths and installed graph export with appropriate baselines, and settle trusted executable selection, the framed identity, and process bounds before production enablement.
