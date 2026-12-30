---
type: is
id: is-01m8q1v33z02v4k2y3qqtq70mr
title: Classify Lean sources and Lake artifacts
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
    target: is-01m8q1v5c844cje1hj43tn1rbx
  - type: blocks
    target: is-01m8q1vbwbw5kegr98jb2gra2d
parent_id: is-01m8q1v1b1rfe7xawc79a4w5xp
hold: null
hold_until: null
review: null
created_at: 2026-11-30T20:20:18.161Z
updated_at: 2026-12-30T15:48:24.093Z
started_at: 2026-12-01T15:20:50.024Z
closed_at: 2026-12-30T15:48:24.093Z
close_reason: "Shipped in fdu 0.8.0 (row measures/type-mix fdu.report/14 #247, Lean/Lake file-type classification, and Lean 4 code-sloc counting #239)."
resolution: null
duplicate_of: null
---
Add a lean file type in crates/fdu-core/rules/file-types.toml for .lean and .hlean, matching linguist and Metabrowser's registry. Do not classify lean-toolchain as Lean. Decide how .olean, .ilean, .ilean.hash, and .trace under .lake/ classify (build output; .ilean is JSON) so a Lean tree's breakdown is legible with --ignored=include. Update fixtures and goldens, reading every changed golden.
