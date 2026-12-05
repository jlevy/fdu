---
type: is
id: is-01m921w939h257fbd2xjhgrffj
title: Qualify native TypeScript class index signature grammar
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels:
  - structure
dependencies: []
parent_id: is-01m91x82yak142kvm2qxvrecee
hold: null
hold_until: null
created_at: 2026-12-05T02:52:35.816Z
updated_at: 2026-12-05T02:56:23.701Z
started_at: 2026-12-05T02:56:23.700Z
---
PR #400 Review A2 found 59 inherited class index signature admission discrepancies among 195 cases. Match the native class-specific count, accessibility, member modifiers, optionality, rest, and initializer rules while preserving readonly/static forms and ordinary keyword names. Keep independently observed lexical refusals outside this fix and record them under fdu-koba or fdu-fxsj. Review A1 introduced list-rule loss is fixed separately at 0d669da3.
