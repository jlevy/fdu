---
type: is
id: is-01m90mp5mvjxtz4t745v44qsb3
title: Align independent TypeScript refusal for parameter modifiers on methods
kind: task
status: closed
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex-js-ts
labels: []
dependencies: []
parent_id: is-01m90jtq88pxaq868zqtrs1rmz
hold: null
hold_until: null
review: null
created_at: 2026-12-04T13:42:49.753Z
updated_at: 2026-12-04T14:14:43.138Z
started_at: 2026-12-04T13:43:20.839Z
closed_at: 2026-12-04T14:14:43.137Z
close_reason: "PR #329 d63b1e53 passed exact independent oracle admission controls, pinned 37/400 authored property replay and all 23 hosted checks. Both frontends refuse the two previously divergent invalid method forms without publishing earlier facts."
resolution: null
duplicate_of: null
---
The parameter-property follow-up on PR #325 independently found two method declarations that the reference admits without facts while Oxc correctly refuses. Add pinned TypeScript grammar evidence and strict dual refusals for generator and computed-name methods with illegal parameter-property modifiers, including an earlier valid constructor. Preserve legal methods named constructor and constructor parameter decorators. The current combined gate already fails closed.

## Notes

Local commit 7af5e95f above fcce0f9b aligns TypeScript method-parameter admission with the existing f12d60e9 Oxc binary. TypeScript 5.9.3 reports TS2369 for generator and computed-name methods in each of ten written access, readonly, and override cases. Both projections now refuse each valid-prefix file without partial facts. Nine positive properties and forty total refusals passed, with legal computed methods and decorators retained. Final pinned replay matched all 37 parameter properties across 400 TypeScript/TSX files. The full five-cohort dialect replay, Node harness tests and atomic-write check passed. Awaiting integration and independent review.
