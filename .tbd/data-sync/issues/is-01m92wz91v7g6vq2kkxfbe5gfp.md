---
type: is
id: is-01m92wz91v7g6vq2kkxfbe5gfp
title: Qualify compiler binding checks around written Python aliases
kind: task
status: open
priority: 1
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m92rwkq53srwzvpnt8t5azst
created_at: 2026-12-05T10:46:05.625Z
updated_at: 2026-12-05T10:46:05.625Z
---
Follow the isolated async/annotation admission and future-directive fixes. Independent controls still reproduce CPython refusals where the candidate admits comprehension iteration-variable rebinding inside a nested lambda, an assignment to __debug__, duplicate lambda parameters, and module-level return elsewhere in the source. Keep exact whole-file admission distinct from written alias facts. Evaluate the pinned Ruff semantic syntax checker and CPython symtable as reusable paths, and replay the full retained populations without hiding mismatch rows.
