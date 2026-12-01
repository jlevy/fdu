---
type: is
id: is-01m8q1v5c844cje1hj43tn1rbx
title: Count Lean code, comment, and blank lines
kind: task
status: in_progress
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels:
  - lean
dependencies:
  - type: blocks
    target: is-01m8q1v9mm7d15kzg61f3rfs1s
parent_id: is-01m8q1v1b1rfe7xawc79a4w5xp
hold: null
hold_until: null
created_at: 2026-11-30T20:20:20.483Z
updated_at: 2026-12-01T15:20:50.383Z
started_at: 2026-12-01T15:20:50.383Z
---
Add Lean to code-sloc: -- line comments; nested /- -/ block comments; /-- and /-! doc comments counted as comments; string literals with escapes; char literals such as 'a' without treating the prime in identifiers such as h' or x'' as a quote; guillemet identifiers; raw strings r"..." and r#"..."#. Hand-classified fixtures across chunk splits, then a differential against tokei 15 and scc 4.x on Mathlib with every disagreement reduced to a minimal file, as the SLOC survey did for C. Bump the analyzer version.
