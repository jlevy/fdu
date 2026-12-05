---
type: is
id: is-01m92wgk4zts22x6tmg2x5zgnp
title: Qualify CPython alias scope legality in lambdas and comprehensions
kind: bug
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m92rwkq53srwzvpnt8t5azst
hold: null
hold_until: null
created_at: 2026-12-05T10:38:04.439Z
updated_at: 2026-12-05T10:39:28.095Z
started_at: 2026-12-05T10:39:28.093Z
---
The corrected B1 487-case original review matrix retains 90 CPython-invalid inputs that Ruff projection still admits: 45 await outside async scopes, 33 eager asynchronous comprehensions outside async scopes, and 12 assignment expressions in a comprehension iterable. Keep the existing annotation and implicit generator boundaries. Compile-only CPython is the oracle. Prototype closes all 90 while preserving the 235 exact and 162 original matched refusal cases, total 487. Add adversarial controls and native CI, test the original source populations, and keep this opt-in until release scope is proven. Prototype audit SHA-256 cea4ca4cee777ad0fc0d44c2cd7f133e80480b9c4bbae94decd2d73a3cdc50cd.
