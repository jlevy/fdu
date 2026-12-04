---
type: is
id: is-01m9041qd5hacb3pvp0b90mxr7
title: Choose an exact extraction implementation per dialect
kind: task
status: in_progress
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m9041rg2sx73ekzwac6fx577
parent_id: is-01m9040fcwfyqxw307b68kye3y
hold: null
hold_until: null
created_at: 2026-12-04T08:52:02.594Z
updated_at: 2026-12-04T09:09:23.089Z
started_at: 2026-12-04T09:07:38.921Z
---
Compare scanner continuation, verified fallback and parser-backed extraction where a partial prototype cannot meet the same contract. Keep parser/tooling dependencies optional or out of the runtime unless justified by portability, memory and performance evidence.

## Notes

Frozen JS/TS evidence attributes large losses to async, nested declarations, expressions, increment/decrement, and TS generic arrows. Masking async misclassified an await-regex template. Evaluate standalone Oxc AST projection against independent TypeScript Compiler API plus held-out fixtures; Python candidate is a pinned native Ruff parser compared to CPython. Preserve default path cost, portability, and explicit peak-memory budgets before production adoption.
