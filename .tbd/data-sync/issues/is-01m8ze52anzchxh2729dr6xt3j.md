---
type: is
id: is-01m8ze52anzchxh2729dr6xt3j
title: Replay native Lean Mathlib header imports through shared fragments
kind: task
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m8ykc588h9rr35hnvgqwtyff
hold: null
hold_until: null
review: null
created_at: 2026-12-04T02:29:23.413Z
updated_at: 2026-12-04T02:51:53.026Z
started_at: 2026-12-04T02:30:58.058Z
closed_at: 2026-12-04T02:51:53.025Z
close_reason: "Draft #298 passed Astra follow-up and all 21 exact standard jobs in 47252948609 plus hosted native Lean in 47252948650 at 1ef36980. FDU replays the four original Mathlib import and command ranges. The tested fallback preserves the earlier verified prefix through comment-depth saturation."
resolution: null
duplicate_of: null
---
Compare all four imports and complete command spans from the exact pinned Mathlib header against native Lean and the private Rust observer across input splits. Explicitly refuse unsupported syntax and malformed original bytes.
