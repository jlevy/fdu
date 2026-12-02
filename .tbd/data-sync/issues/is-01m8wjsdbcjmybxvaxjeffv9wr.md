---
type: is
id: is-01m8wjsdbcjmybxvaxjeffv9wr
title: "PR #239 D1: preserve dotted continuation after an escaped Lean name"
kind: bug
status: open
priority: 2
version: 1
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
labels: []
dependencies: []
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-12-02T23:52:41.065Z
updated_at: 2026-12-02T23:52:41.065Z
---
Astra traced escaped Lean names followed by .r losing identifier context. Add escaped-component continuation, a contrasting direct character literal, and chunk-window regressions. Review D https://github.com/jlevy/fdu/pull/239#issuecomment-7362323973.
