---
type: is
id: is-01m8q2mgzahs06ntch32y9g0p6
title: Fit the index arena where bulk construction ends
kind: task
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-08-31-fdu-streaming-performance-parity.md
delegate: claude-code@vm
labels:
  - performance
  - memory
dependencies: []
parent_id: is-01kzwk20wzb7qcahfa3hq6mn4f
hold: null
hold_until: null
created_at: 2026-11-30T20:34:11.562Z
updated_at: 2026-11-30T20:34:20.844Z
started_at: 2026-11-30T20:34:20.843Z
---
A walk, opened discovery, and a snapshot load leave the entry arena up to half empty after doubling (524,288 slots for 301,105 entries, about 100 B/entry of live heap at 300k). Fit it where each producer's growth ends, with small headroom, or reserve it once from a known count. Measure live heap B/entry at 50k and 300k with identical outputs.
