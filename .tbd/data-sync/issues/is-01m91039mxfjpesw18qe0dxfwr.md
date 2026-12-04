---
type: is
id: is-01m91039mxfjpesw18qe0dxfwr
title: Qualify authored CommonJS export assignments and local anchors
kind: task
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex-js-ts
labels:
  - structure
dependencies: []
parent_id: is-01m90swrghnyrs209f95c4hhtn
hold: null
hold_until: null
created_at: 2026-12-04T17:02:14.172Z
updated_at: 2026-12-04T17:21:37.649Z
started_at: 2026-12-04T17:02:29.321Z
---
Compare independent TypeScript and Oxc projections of authored top-level CommonJS export writes and unique direct same-file RHS declaration anchors on the entire pinned ESLint lib source cohort. Explicitly account for wrapper shadowing, plus alias, dynamic and unavailable cases. Scope occurrences and lexical anchors independently from runtime export-object identity or final values.

## Notes

Local proof 060ea8a1c62a345f5bc9868a31b2e894ab3239eb. Pinned Node 24.18.0, TypeScript 5.9.3 and Oxc 0.95.0 agreed on all 392 original ESLint lib inputs, 394 assignment occurrences and 799 first-level object members, including 175 unique direct same-file authored declaration anchors. One file has zero assignments. No wrapper declarations or out-of-scope forms occurred in the originals, and focused controls exercise those bounds. All five focused test groups passed. Workflow suffix replay produced a byte-identical whole-corpus receipt (SHA-256 a5de68cf41750b7c764ef164700eb973d137633da81a100ec0af9f57ff9b6a17). This proof covers written assignments and lexical anchors. Runtime export-object identity, final values and alias/mutation analysis remain separate. Awaiting independent review and hosted CI.
