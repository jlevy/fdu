---
type: is
id: is-01m90zfqz5z9fqck8ghz3a3jj6
title: Qualify Oxc alias type-parameter reference identities
kind: task
status: in_progress
priority: 1
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m9041npr2dnnm5zcq82rsccb
child_order_hints:
  - is-01m910pja3ma92h7eqn5kgkrm6
hold: null
hold_until: null
review: pending
review_changed_at: 2026-12-04T17:04:55.185Z
created_at: 2026-12-04T16:51:33.477Z
updated_at: 2026-12-04T17:12:45.634Z
started_at: 2026-12-04T16:53:34.382Z
---
Implement an independent Oxc AST candidate for alias-owned generic parameter identity at authored alias RHS reference roots, using #349 isolated TypeScript compiler receipts only as comparison evidence. Inspect and define exact scope first; distinguish function or method generics, mapped and infer scopes, qualified namespace roots, imports, duplicate names, and original byte anchors. Preserve all 1618 rows across 403 originals and retain other compiler bindings separately. Add held-out controls, five pinned replays, QA runbook and CI wiring. No project/module/runtime resolution or production graph admission claim.

## Notes

Implemented locally at ea61e2a55385795ea319dd26594e994667134629 on codex/native-ts-alias-parameter-candidate, based on assigned #351 commit 1e34f28fe899d47171ebc73161b86c192670bc4d. Seven files add the Oxc candidate/comparator, seven held-out control groups, native corpus workflow and shell/dialect gates, QA definitions and plan guidance. Candidate extraction accepts only Oxc and original bytes; compiler receipt comparison happens afterward.

The lexical projection models alias generic parameter declarations, shadowing in function/constructor/method/call signatures, mapped keys including constraints, infer declarations in their own constraints and their conditional true branch, and separate namespace lookup for qualified roots. Other compiler bindings remain separately serialized. Expression scopes inside alias RHS that need broader lexical resolution fail explicitly. This does not qualify other targets, semantic validity, project/module/runtime resolution or public graph admission.

Validation at the exact local head: all 18 focused TypeScript control groups pass (seven new, seven binding oracle, four written alias references); full hosted dialect script rehearsal passes using existing binaries and packages. Five canonical candidate replays compare all 403 originals and 1618 roots, including the separate true-zero witness, with 39 exact parameter identities and zero disagreements. Cohorts: tbd 391 files/81 roots/4 parameters; Radix 6/48/3; compiler enums 2/1488/31; import types 3/1/1; VS Code 1/0/0. The remaining 1579 roots retain 1471 in-file, 83 source import and 25 unavailable compiler observations. Pinned docs-format and docs-format-check, atomic-write audit, Node/Bash syntax, parsed YAML trigger/test wiring and diff checks pass.

Durable evidence is typescript-alias-parameters/summary.json with five hashed receipts and hosted-rehearsal.log in the current session evidence directory. No build, dependency installation or push. Full make check and independent review remain with the coordinator. Merged exact #353 a60a3dee418fba98c8992fb20f8056591431a84d without rewriting history. New local head bea8da07e44bcb511b32a7fe79b36c3706cbf133. Comparator, fixture and both corpus driver blobs remain byte-identical to tested ea61e2a5. The complete native-tools workflow step and TypeScript path filters are unchanged; the whole workflow also carries the Python gate additions from below. A documentation insertion conflict retains both Python and TypeScript paragraphs. No tests or builds after merge during the coordinator timing window; full handoff gate and independent review remain pending.
