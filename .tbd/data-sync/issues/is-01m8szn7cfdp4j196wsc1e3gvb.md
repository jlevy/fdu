---
type: is
id: is-01m8szn7cfdp4j196wsc1e3gvb
title: "PR #229 B1: Structure records depend on the line counter's lexer, but cache identity treats the units as independent"
kind: bug
status: closed
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies: []
parent_id: is-01m8szmkz0q619tg1gvhwdgkv5
created_at: 2026-12-01T23:39:52.078Z
updated_at: 2026-12-02T00:09:14.803Z
closed_at: 2026-12-02T00:09:14.801Z
close_reason: "Addressed in 1f0b7c0d on PR #229; dispositions posted at https://github.com/jlevy/fdu/pull/229#issuecomment-7330202370"
resolution: null
duplicate_of: null
---
Review B, High. The scanner consumes code-sloc-v1's lexical state, so a structure record depends on that lexer; the per-unit identity lists only a unit's own analyzers. Declare the dependency in the structure unit's identity (or give scanners their own lexer) and add a tier 1 test that a code analyzer bump misses the structure set.
