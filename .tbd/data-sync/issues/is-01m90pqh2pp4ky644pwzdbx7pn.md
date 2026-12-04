---
type: is
id: is-01m90pqh2pp4ky644pwzdbx7pn
title: Match Ruff lexical class-base scope with the CPython oracle
kind: task
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m90ny97cp5g6gb1nnr4hdyad
hold: null
hold_until: null
review: null
created_at: 2026-12-04T14:18:31.381Z
updated_at: 2026-12-04T15:00:01.070Z
started_at: 2026-12-04T14:27:34.717Z
closed_at: 2026-12-04T15:00:01.069Z
close_reason: "Draft #335 f051996d passed exact hosted and independent qualification for all 779 simple lookup classes on 377 original files. Compound coverage continues in fdu-hjlt and production target linking under the language and graph tasks."
resolution: null
duplicate_of: null
---
Implement and compare a Ruff AST scope candidate against the pinned CPython class-base compiler records. Include whole-function shadowing, parameters, global and nonlocal, enclosing class namespaces, generic parameter scopes and original UTF-8 spans. Grade supported loads and preserve compound/unsupported or optimizer absence separately. Do not claim runtime graph entity targets.
