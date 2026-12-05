---
type: is
id: is-01m9040fcwfyqxw307b68kye3y
title: Ship code structure only after exact whole-source qualification
kind: epic
status: in_progress
priority: 1
version: 18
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
updated_at: 2026-12-05T17:43:41.828Z
started_at: 2026-12-04T08:52:06.483Z
---
Release criterion: exact agreement on every supported, predeclared language/dialect/entity/attribute/relationship projection in the registered whole-file corpora and adversarial fixtures. Zero missing, extra, mismatched, or incomplete supported records, with honest unsupported and unresolved outcomes. Finish cross-surface graph export/cache parity, performance, independent review and final release evidence.

## Notes

The draft formal stack #357 is current through #443 at d31587c4, with all 40 guided steps verified in Metabrowser and mirrored in #365. Latest published heads #439–#443 each passed 23 applicable hosted checks. #439 and #440 cleared their scoped local and review gates. #441 private capture passed its full local gate and Astra follow-up. #442 fixes the adjacent JSX comment admission mismatch; later context, class-role, trivia, and generator gaps remain tracked. #443 agrees with pinned CPython on 2,257 original files and its retained controls; Astra found a class-owned annotation-scope gap and the correction has local replay evidence. Broader compiler bindings, production graph equivalence, larger Rust/Lean scopes and controlled performance are still open. Release v0.7.0 is the stability baseline.
