---
type: is
id: is-01m90pqh2pp4ky644pwzdbx7pn
title: Match Ruff lexical class-base scope with the CPython oracle
kind: task
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m90ny97cp5g6gb1nnr4hdyad
created_at: 2026-12-04T14:18:31.381Z
updated_at: 2026-12-04T14:18:31.381Z
---
Implement and compare a Ruff AST scope candidate against the pinned CPython class-base compiler records. Include whole-function shadowing, parameters, global and nonlocal, enclosing class namespaces, generic parameter scopes and original UTF-8 spans. Grade supported loads and preserve compound/unsupported or optimizer absence separately. Do not claim runtime graph entity targets.
