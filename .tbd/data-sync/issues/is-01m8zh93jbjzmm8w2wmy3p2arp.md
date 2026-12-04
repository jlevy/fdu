---
type: is
id: is-01m8zh93jbjzmm8w2wmy3p2arp
title: Compare scanner observations across larger pinned source trees in all five languages
kind: task
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8ykc588h9rr35hnvgqwtyff
hold: null
hold_until: null
review: null
created_at: 2026-12-04T03:24:01.482Z
updated_at: 2026-12-04T04:18:39.246Z
started_at: 2026-12-04T03:24:16.571Z
closed_at: 2026-12-04T04:18:39.245Z
close_reason: "Completed whole-source replay on 2,036 original files across five languages and retained per-file baseline evidence. Draft #302 independently reviewed and exact-head general CI 47264112221 plus native Lean 47264112179 passed. Later language coverage and graph QA remain tracked separately."
resolution: null
duplicate_of: null
---
Replay whole public source files through the existing test-only scanner observers and the pinned native frontends for JavaScript, TypeScript, Python, Rust and Lean. Keep original byte denominators, invalid input and context loss visible. Record exact spans, missing and false facts, and chunk/EmptySink equivalence where applicable. Keep coverage by facet and speed qualification separate.
