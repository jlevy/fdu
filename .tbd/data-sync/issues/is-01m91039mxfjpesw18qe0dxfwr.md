---
type: is
id: is-01m91039mxfjpesw18qe0dxfwr
title: Qualify authored CommonJS export assignments and local anchors
kind: task
status: in_progress
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex-js-ts
labels:
  - structure
dependencies: []
parent_id: is-01m90swrghnyrs209f95c4hhtn
hold: null
hold_until: null
created_at: 2026-12-04T17:02:14.172Z
updated_at: 2026-12-04T17:29:41.631Z
started_at: 2026-12-04T17:02:29.321Z
---
Compare independent TypeScript and Oxc projections of authored top-level CommonJS export writes and unique direct same-file RHS declaration anchors on the entire pinned ESLint lib source cohort. Explicitly account for wrapper shadowing, plus alias, dynamic and unavailable cases. Scope occurrences and lexical anchors independently from runtime export-object identity or final values.

## Notes

Local proof 060ea8a1c62a345f5bc9868a31b2e894ab3239eb. Pinned Node 24.18.0, TypeScript 5.9.3 and Oxc 0.95.0 agreed on all 392 original ESLint lib inputs, 394 assignment occurrences and 799 first-level object members, including 175 unique direct same-file authored declaration anchors. One file has zero assignments. No wrapper declarations or out-of-scope forms occurred in the originals, and focused controls exercise those bounds. All five focused test groups passed. Workflow suffix replay produced a byte-identical whole-corpus receipt (SHA-256 a5de68cf41750b7c764ef164700eb973d137633da81a100ec0af9f57ff9b6a17). This proof covers written assignments and lexical anchors. Runtime export-object identity, final values and alias/mutation analysis remain separate. Awaiting independent review and hosted CI.

Independent review fixes at 63ca6451667cbd3f0d3e26804f2c296a2fe2a094. Sloppy ordinary block functions make same-name receiver and value links explicitly unqualified for Annex B, including conservative lexical-barrier cases. TypeScript now independently counts authored direct and wrapper-scoped conditional declarations. Left spans exclude outer target parentheses and retain interior trivia; full assignment spans preserve the written envelope. Node-admitted Annex B HTML comments are recorded as TS1109 disagreements. All nine pinned controls passed, 392/392 ESLint originals remain exact with unchanged anchor and occurrence counts, and the hosted suffix produces the same receipt locally (SHA-256 79cecf97986cb5a0215300af6a1115f04707258e13584f3592dee542b1bacc50). Awaiting independent follow-up and hosted CI.
