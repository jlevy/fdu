---
type: is
id: is-01m8q1v5c844cje1hj43tn1rbx
title: Count Lean code, comment, and blank lines
kind: task
status: closed
priority: 2
version: 6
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
review: null
created_at: 2026-11-30T20:20:20.483Z
updated_at: 2026-12-30T15:48:24.108Z
started_at: 2026-12-01T15:20:50.383Z
closed_at: 2026-12-30T15:48:24.108Z
close_reason: "Shipped in fdu 0.8.0 (row measures/type-mix fdu.report/14 #247, Lean/Lake file-type classification, and Lean 4 code-sloc counting #239)."
resolution: null
duplicate_of: null
---
Add Lean to code-sloc: -- line comments; nested /- -/ block comments; /-- and /-! doc comments counted as comments; string literals with escapes; char literals such as 'a' without treating the prime in identifiers such as h' or x'' as a quote; guillemet identifiers; raw strings r"..." and r#"..."#. Hand-classified fixtures across chunk splits, then a differential against tokei 15 and scc 4.x on Mathlib with every disagreement reduced to a minimal file, as the SLOC survey did for C. Bump the analyzer version.

## Notes

Review A on #239 (2026-12-01): the Mathlib differential now covers tokei 14.0.0, tokei 15.0.0 (identical to 14 on every file), and scc 4.1.0 (agrees with fdu on 9,341 of 9,356 files; counts code after a close as fdu does and, like tokei, reads no Lean strings). Evidence and minimal files: docs/project/research/evidence/lean-sloc-mathlib-2026-12-01.md, explorations/lean-sloc/ (commit 5fb87dd6). Lean fixes for /-/- and x.r" in 2547851d. Non-Lean cost: H200 to H202, exp-230 to exp-233.
