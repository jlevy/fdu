---
type: is
id: is-01m9041qd5hacb3pvp0b90mxr7
title: Choose an exact extraction implementation per dialect
kind: task
status: open
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m9041rg2sx73ekzwac6fx577
parent_id: is-01m9040fcwfyqxw307b68kye3y
created_at: 2026-12-04T08:52:02.594Z
updated_at: 2026-12-04T08:52:03.712Z
---
Compare scanner continuation, verified fallback and parser-backed extraction where a partial prototype cannot meet the same contract. Keep parser/tooling dependencies optional or out of the runtime unless justified by portability, memory and performance evidence.
