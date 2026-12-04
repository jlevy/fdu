---
type: is
id: is-01m90wkp2v2m7akk6sdk38t4s9
title: Qualify isolated TypeScript alias-reference bindings
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m90tmnydcxab1pqztm553nbm
hold: null
hold_until: null
created_at: 2026-12-04T16:01:16.890Z
updated_at: 2026-12-04T16:01:30.976Z
started_at: 2026-12-04T16:01:30.975Z
---
Use the pinned public TypeScript Program and TypeChecker in a single-file noLib/noResolve host to classify all 1,618 authored alias RHS references already qualified by PR #345. Preserve each exact original anchor, in-file declaration and type-parameter identities, source import bindings, qualified-name segment evidence, and explicit unavailable results. Replay all registered original cohorts and the separate zero witness, with independent labeled controls. Keep module, project, and runtime target resolution outside this proof. Branch codex/native-ts-alias-binding-oracle.
