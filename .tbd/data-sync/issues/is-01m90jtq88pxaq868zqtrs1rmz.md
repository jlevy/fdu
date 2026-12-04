---
type: is
id: is-01m90jtq88pxaq868zqtrs1rmz
title: Qualify written TypeScript constructor parameter properties
kind: task
status: in_progress
priority: 1
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex-js-ts
labels:
  - structure
dependencies: []
parent_id: is-01m9041npr2dnnm5zcq82rsccb
child_order_hints:
  - is-01m90mp5mvjxtz4t745v44qsb3
hold: null
hold_until: null
created_at: 2026-12-04T13:10:21.703Z
updated_at: 2026-12-04T13:42:49.753Z
started_at: 2026-12-04T13:10:27.505Z
---
Compare the original binding identifier, class owner, written accessibility, readonly, override and optional flags, and original type and initializer spans in immediate implementation constructors of named class declarations. Require independent Oxc and TypeScript agreement on hand-labelled controls and pinned full TS and TSX source files.

## Notes

Commits 97ace5b4 and fcce0f9b qualify authored constructor parameter properties and fix the A1 whole-source admission gap. A held-out valid-prefix file followed by an invalid override constructor produced two facts before the fix and clean status 2 with zero stdout after. Oxc and TypeScript now agree on nine positive cases and thirty refusal controls. Final original replays match 34/34 across tbd and 3/3 in the existing pinned VS Code source. The five-cohort dialect command, Rustfmt, Clippy, fourteen Rust tests, Node controls and atomic-write audit passed locally. Awaiting independent follow-up and hosted execution on the published head.
