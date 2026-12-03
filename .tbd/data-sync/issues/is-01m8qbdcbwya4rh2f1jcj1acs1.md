---
type: is
id: is-01m8qbdcbwya4rh2f1jcj1acs1
title: Per-analyzer content record sets in the content cache
kind: task
status: in_progress
priority: 2
version: 14
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8q1w4q81cxzr1g2532p2ct0
  - type: blocks
    target: is-01m8q1v9mm7d15kzg61f3rfs1s
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
child_order_hints:
  - is-01m8wjw046mtg9w54xk416jq3k
  - is-01m8wjw0gvr5kbam6ytfds7yrm
  - is-01m8wjw1beb67t11bnrzryqebh
  - is-01m8wkhgdzhf69hpx33z97ahjv
  - is-01m8wyvnm2gkyeqprtcpcjpf66
hold: null
hold_until: null
created_at: 2026-11-30T23:07:34.650Z
updated_at: 2026-12-03T03:23:37.974Z
started_at: 2026-12-01T15:21:55.879Z
---
Split the content sidecar into one record set per analyzer unit (lines, code, words, structure), each admitted under its own identity (engine, entry tier, that unit's analyzers, versions, and options), per the plan (docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md, phase 1). A request loads the sets for the units it names, analyzes only files whose fingerprint no longer matches in a set it needs, and writes back only the sets it changed. Guarantees: no eviction across units (today --analyze=code, then words, then code reads all 39,370 files of this repository three times, about 7 s each); a version bump invalidates only its own set; cached and cold answers are byte-identical; each set has its own caps and a set over its cap is skipped and reported. FORMAT_VERSION moves, so the first run after upgrading reads every file once. Extend the path-independence test and add a cached-against-cold differential.

## Notes

PR #241 (draft, stacked on #239 in stack 240). Head f86cd648.
