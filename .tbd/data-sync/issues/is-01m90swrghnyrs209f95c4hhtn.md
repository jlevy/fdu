---
type: is
id: is-01m90swrghnyrs209f95c4hhtn
title: Qualify original CommonJS require occurrences and source targets
kind: task
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041n8ytqq3g1z21sbckgn6
created_at: 2026-12-04T15:13:48.560Z
updated_at: 2026-12-04T15:13:48.560Z
---
Register a pinned original CommonJS corpus with positive literal require calls and an independent labelled scope fixture. Compare byte ranges, decoded specifiers, and lexical binding of require separately from ESM. Exercise shadowing, assignment, member calls, optional calls, templates, nonliteral arguments, malformed sources and mixed module syntax. Advance source-only target comparison with pinned Node createRequire.resolve under a controlled inventory only after occurrence parity and explicit runtime binding exclusions. Never load source modules.
