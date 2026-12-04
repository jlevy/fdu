---
type: is
id: is-01m8zh93jbjzmm8w2wmy3p2arp
title: Compare scanner observations across larger pinned source trees in all five languages
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8ykc588h9rr35hnvgqwtyff
hold: null
hold_until: null
created_at: 2026-12-04T03:24:01.482Z
updated_at: 2026-12-04T03:24:16.572Z
started_at: 2026-12-04T03:24:16.571Z
---
Replay whole public source files through the existing test-only scanner observers and the pinned native frontends for JavaScript, TypeScript, Python, Rust and Lean. Keep original byte denominators, invalid input and context loss visible. Record exact spans, missing and false facts, and chunk/EmptySink equivalence where applicable. Keep coverage by facet and speed qualification separate.
