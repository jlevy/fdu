---
type: is
id: is-01m8qanqm99qpktehgqjr4yjbs
title: "PR #223 A3: Rust compatibility claims for item 6 and U8 are inaccurate (Medium)"
kind: bug
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qan6bs7g5b5n6xhaghr22m
hold: null
hold_until: null
created_at: 2026-11-30T22:54:39.753Z
updated_at: 2026-11-30T22:54:45.935Z
started_at: 2026-11-30T22:54:45.935Z
---
Medium. Plan 1 lines 416-421 and 531-532; plan 2 lines 234-240 and 473-479 at ed367083. ChangeRequest and RollUpSummary are exhaustive structs with public fields; adding fields breaks struct-literal callers (cargo-semver-checks constructible_struct_adds_field). U8 also changes Python's RollUpSummary and #226's positional row tuple. Fix: state both as breaking for the 0.x minor that carries them, or decide how public structs evolve (#[non_exhaustive] with constructors, or Default plus ..) before item 6 and U8. PR #223, review https://github.com/jlevy/fdu/pull/223#issuecomment-7294021912
