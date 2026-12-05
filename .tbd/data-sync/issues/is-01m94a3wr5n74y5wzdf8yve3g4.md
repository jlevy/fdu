---
type: is
id: is-01m94a3wr5n74y5wzdf8yve3g4
title: Qualify empty TypeScript const and var declarations in the isolated syntactic profile
kind: bug
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041npr2dnnm5zcq82rsccb
created_at: 2026-12-05T23:55:02.788Z
updated_at: 2026-12-05T23:55:02.788Z
---
Independent fdu-e184 review found inherited false refusals of original const ; and var ; syntax. TypeScript 5.9.3 isolated syntactic query admits both and the semantic pass emits diagnostic 1123. Existing and candidate SWC profile refuse them identically. Retain complete records, source ranges, strict/raw behavior, let ; positive, and unrelated syntax negatives. Cover placement and typed TS/TSX extensions independently of empty JSX attributes and U+200B trivia. Evidence E/review-empty-jsx-attributes/minimized.json.
