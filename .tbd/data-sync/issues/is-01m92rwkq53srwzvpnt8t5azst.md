---
type: is
id: is-01m92rwkq53srwzvpnt8t5azst
title: Qualify written Python type aliases against CPython
kind: task
status: in_progress
priority: 1
version: 7
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m9041mvsdka6k0gpw8tbg00c
child_order_hints:
  - is-01m92vdb5jrvzm52q0exjv9989
  - is-01m92vwncg3xh21vjf3t6g05xw
  - is-01m92wgk4zts22x6tmg2x5zgnp
  - is-01m92wz91v7g6vq2kkxfbe5gfp
  - is-01m931bna3mv8j1mam320z6764
hold: null
hold_until: null
created_at: 2026-12-05T09:34:43.940Z
updated_at: 2026-12-05T12:02:45.698Z
started_at: 2026-12-05T09:34:45.548Z
---
Add an opt-in native Python 3.12 PEP 695 type-statement projection. Compare exact written alias names, name/statement/right-hand-side byte ranges, and lexical class/function owners against CPython. Keep separate existing declaration and type-parameter outputs compatible. FDU and Metabrowser have 190 real positive statements across 73 original files and 377 zero-record files; validate all 450 unmodified originals. Exercise compound suites, scopes, Unicode, delimiters, invalid whole-source cases and grammar profile boundaries. Classic assignments, resolved annotation targets and public production admission remain separate work.
