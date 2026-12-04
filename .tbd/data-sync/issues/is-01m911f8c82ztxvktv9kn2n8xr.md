---
type: is
id: is-01m911f8c82ztxvktv9kn2n8xr
title: Qualify direct TypeScript same-source type targets
kind: task
status: in_progress
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m9041npr2dnnm5zcq82rsccb
hold: null
hold_until: null
review: pending
review_changed_at: 2026-12-04T17:51:42.871Z
created_at: 2026-12-04T17:26:14.663Z
updated_at: 2026-12-04T17:51:42.871Z
started_at: 2026-12-04T17:29:48.041Z
---
Independently qualify Oxc links from simple unqualified direct source alias RHS references to unique direct same-source class, interface, type_alias or enum declarations. Determine scope and collisions from authored AST structure before consulting the existing compiler binding receipt. Support forward declarations; retain generic, type-local, qualified, nested, imported, duplicate and merged-name exclusions explicitly. Compare every original denominator row, actual target kind and original declaration/name anchors. Add held-out controls, five pinned replays, CI and QA/spec guidance within eight files. No public graph, project/import target, semantic validity or full TypeScript binding claim.

## Notes

Implemented locally in 327a62087beaf9a9f2d3a97744b609515a050e1f on codex/native-ts-direct-type-declarations, based on #359 dde65b87cfef09224a9f7a230cc4a719c8afc926. Seven-file scope; original branch preserved. Draft #360 exists from parent publication; parent will update it after independent review.

Independent Oxc authored-scope candidate and separate TypeScript AST qualification retain all 403 original files / 1,618 written references. Exact compiler target identity for 1,057 occurrences: 888 interfaces, 167 aliases, 2 enums. Remaining 561 occurrences retain explicit exclusions and full compiler evidence. Class targets covered by held-out controls, no original-corpus positives. No graph admission or project resolution claim.

Validation: 25 pertinent TypeScript groups passed; final direct seven groups rerun with accessor-signature regression. All five final original-cohort receipts are byte-identical to initial replay and hosted script receipts. Hosted dialect driver, exact tbd shell gate, parsed workflow trigger/test, workflow security guard, docs-format/docs-format-check, syntax, diff whitespace, and atomic-write audit passed. No builds or installs; full make check remains a separate handoff gate. Local accessor exclusion mismatch fixed for both type literals and interfaces, with class-expression boundary preserved.

Durable evidence: session visualization typescript-direct-type-targets/summary.json and accessor-fix/summary.json, including all ten initial/hosted and five final receipt hashes, controls, original pins and exact source blobs. Independent Astra reviewer has final immutable head. No child push.
