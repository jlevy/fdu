---
type: is
id: is-01m94a3wr5n74y5wzdf8yve3g4
title: Qualify empty TypeScript const and var declarations in the isolated syntactic profile
kind: bug
status: in_progress
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m9041npr2dnnm5zcq82rsccb
hold: null
hold_until: null
created_at: 2026-12-05T23:55:02.788Z
updated_at: 2026-12-06T19:29:25.902Z
started_at: 2026-12-06T19:22:01.658Z
---
Independent fdu-e184 review found inherited false refusals of original const ; and var ; syntax. TypeScript 5.9.3 isolated syntactic query admits both and the semantic pass emits diagnostic 1123. Existing and candidate SWC profile refuse them identically. Retain complete records, source ranges, strict/raw behavior, let ; positive, and unrelated syntax negatives. Cover placement and typed TS/TSX extensions independently of empty JSX attributes and U+200B trivia. Evidence E/review-empty-jsx-attributes/minimized.json.

## Notes

Scoped investigation confirms the existing SWC program parsing path requires the first binding and can lose the program body at an empty declaration. Assessing a structurally justified opt-in repair/alternate route against exact TypeScript syntactic and semantic witnesses, without changing raw SWC/defaults.

The expanded exact structural evidence proves SWC discards the program body and truncates the span in seven original placements, including legitimate surrounding and nested classes. Diagnostic suppression cannot preserve full source facts. In the sealed 306-source matrix (250 TypeScript and 56 JavaScript), 208 typed cases are admitted by the pinned compiler syntactic query; the current profile refuses 157 of those and has zero false admissions across the targeted set. The QA-only proof leaves existing production profiles unchanged. Its 76 native tests, focused structural regression, formatting and Clippy passed. Select maintained parser recovery or a separately qualified compiler-backed provider before promoting this syntax. Evidence E/typescript-empty-declarations/next-route.md and receipt SHA 94f251f770abf8d213ed98e2e577f36cce08b2d5c41f65e74830376160d2a1f6. Keep fdu-oyrg separate.
