---
type: is
id: is-01m9040fcwfyqxw307b68kye3y
title: Ship code structure only after exact whole-source qualification
kind: epic
status: in_progress
priority: 1
version: 17
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
child_order_hints:
  - is-01m9041kzy3n9g78nfdn9zxhsw
  - is-01m9041mekpr7n2p5sqs8sj2pv
  - is-01m9041mvsdka6k0gpw8tbg00c
  - is-01m9041n8ytqq3g1z21sbckgn6
  - is-01m9041npr2dnnm5zcq82rsccb
  - is-01m9041p4e7tc34td3rt75bmar
  - is-01m9041phk58x1x33e3jsq9bfd
  - is-01m9041py4wz2r8j3f43ncngbp
  - is-01m9041qd5hacb3pvp0b90mxr7
  - is-01m9041r0c2sceknnwdtjg9fr7
  - is-01m9041rg2sx73ekzwac6fx577
  - is-01m9041rzknkemge2y5dqct3e6
hold: null
hold_until: null
created_at: 2026-12-04T08:51:21.627Z
updated_at: 2026-12-04T22:59:40.789Z
started_at: 2026-12-04T08:52:06.483Z
---
Release criterion: exact agreement on every supported, predeclared language/dialect/entity/attribute/relationship projection in the registered whole-file corpora and adversarial fixtures. Zero missing, extra, mismatched, or incomplete supported records, with honest unsupported and unresolved outcomes. Finish cross-surface graph export/cache parity, performance, independent review and final release evidence.

## Notes

Formal guided stack #357 is current through draft #370. PR #367 (initializer traces), #368 (written module choices), and #369 (JavaScript module arrows) each passed all 23 hosted checks. #368 independently matches 9,528 original-byte lookup records across 273 originals. #369 matches 320 scoped bindings across 946 originals, including a Preact JSX demo. #370 at 3ace1288 passes native Rust tests and the exact original TS/TSX and ES5 comparison steps for 5,863 interface members across 400 originals. All 23 hosted checks passed. The retained native receipts match all 5,863 interface member records with zero disagreements. Astra reviews are posted at current heads. Full local make check still requires spud-ext2, and none of these private or standalone proofs ships a public graph. The next Python tasks are fdu-zqf1 for canonical source-module identity and fdu-ubow for bounded SCC and coverage outcomes.

Guided stack 357 now contains drafts #380 JavaScript restricted syntax, #381 TypeScript inherited grammar, and #382 Python authored imported bases above the green benchmark draft #379. The supported Node/TypeScript/CPython reference controls and pinned original checks pass. Native hosted runs on the new heads and deep reviews remain in progress. Keep full graph integration fdu-23kl and the performance gates fdu-fsan open.
