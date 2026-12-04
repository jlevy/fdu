---
type: is
id: is-01m90mp5mvjxtz4t745v44qsb3
title: Align independent TypeScript refusal for parameter modifiers on methods
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex-js-ts
labels: []
dependencies: []
parent_id: is-01m90jtq88pxaq868zqtrs1rmz
hold: null
hold_until: null
created_at: 2026-12-04T13:42:49.753Z
updated_at: 2026-12-04T13:43:20.839Z
started_at: 2026-12-04T13:43:20.839Z
---
The parameter-property follow-up on PR #325 independently found two method declarations that the reference admits without facts while Oxc correctly refuses. Add pinned TypeScript grammar evidence and strict dual refusals for generator and computed-name methods with illegal parameter-property modifiers, including an earlier valid constructor. Preserve legal methods named constructor and constructor parameter decorators. The current combined gate already fails closed.
