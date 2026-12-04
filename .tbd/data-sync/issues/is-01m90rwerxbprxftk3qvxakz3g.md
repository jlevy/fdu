---
type: is
id: is-01m90rwerxbprxftk3qvxakz3g
title: Qualify written TypeScript heritage reference occurrences
kind: task
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex-js-ts
labels:
  - structure
dependencies: []
parent_id: is-01m9041npr2dnnm5zcq82rsccb
hold: null
hold_until: null
created_at: 2026-12-04T14:56:10.012Z
updated_at: 2026-12-04T15:06:17.297Z
started_at: 2026-12-04T14:57:36.795Z
---
Compare class extends, class implements and interface extends on pinned TypeScript and TSX originals using independent TypeScript and Oxc ASTs. Record authored lexical ownership, reference shape, original byte spans, type argument spans, and class heritage expressions without resolving symbols or executing source.

## Notes

Local 7e5ed9d6 above 8db010b5 qualifies written named-class extends/implements and interface extends against independent TypeScript 5.9.3 and pinned Oxc Node 0.95.0. All 693 occurrences match on 400 original pinned files, including 106 class extends, three class implements, and 584 interface extends. Nineteen references carry 27 top-level type arguments. Real references are all identifiers. Fourteen hand-labelled TSX references verify qualified and dynamic expression shapes, type arguments and original byte spans, with five excluded carrier references and 19 whole-source refusal controls. Legacy Node oracle and atomic-write audit passed. Awaiting stack integration and independent review.
