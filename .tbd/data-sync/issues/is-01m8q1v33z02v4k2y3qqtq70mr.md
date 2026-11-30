---
type: is
id: is-01m8q1v33z02v4k2y3qqtq70mr
title: Classify Lean sources and Lake artifacts
kind: task
status: open
priority: 2
version: 3
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
labels:
  - lean
dependencies:
  - type: blocks
    target: is-01m8q1v5c844cje1hj43tn1rbx
  - type: blocks
    target: is-01m8q1vbwbw5kegr98jb2gra2d
parent_id: is-01m8q1v1b1rfe7xawc79a4w5xp
created_at: 2026-11-30T20:20:18.161Z
updated_at: 2026-11-30T20:21:15.560Z
---
Add a lean file type in crates/fdu-core/rules/file-types.toml for .lean and .hlean, matching linguist and Metabrowser's registry. Do not classify lean-toolchain as Lean. Decide how .olean, .ilean, .ilean.hash, and .trace under .lake/ classify (build output; .ilean is JSON) so a Lean tree's breakdown is legible with --ignored=include. Update fixtures and goldens, reading every changed golden.
