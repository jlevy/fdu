---
type: is
id: is-01m8q2mgzahs06ntch32y9g0p6
title: Fit the index arena where bulk construction ends
kind: task
status: closed
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-08-31-fdu-streaming-performance-parity.md
delegate: claude-code@vm
labels:
  - performance
  - memory
dependencies: []
parent_id: is-01kzwk20wzb7qcahfa3hq6mn4f
hold: null
hold_until: null
review: null
created_at: 2026-11-30T20:34:11.562Z
updated_at: 2026-12-23T16:53:30.566Z
started_at: 2026-11-30T20:34:20.843Z
closed_at: 2026-12-23T16:53:30.566Z
close_reason: "Integrated arena fit (ARENA_HEADROOM_DIVISOR=32, fit_storage, try_reserve_exact) in Block 5 PR #501 (a2e154b00, 60cbbf736); measured in exp-245 & exp-246 (RSS -19.8% to -48.3%); 21/21 CI green."
resolution: null
duplicate_of: null
---
A walk, opened discovery, and a snapshot load leave the entry arena up to half empty after doubling (524,288 slots for 301,105 entries, about 100 B/entry of live heap at 300k). Fit it where each producer's growth ends, with small headroom, or reserve it once from a known count. Measure live heap B/entry at 50k and 300k with identical outputs.
