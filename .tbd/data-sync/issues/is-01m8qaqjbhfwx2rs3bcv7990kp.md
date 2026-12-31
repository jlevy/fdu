---
type: is
id: is-01m8qaqjbhfwx2rs3bcv7990kp
title: Observation degrades instead of failing (decision 7)
kind: task
status: in_progress
priority: 2
version: 12
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: antigravity-7b791e1d@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01mb4m7t5z1a3q1vs3157h3z17
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T22:55:39.889Z
updated_at: 2026-12-31T08:57:40.393Z
started_at: 2026-12-01T02:02:31.243Z
---
Gaps G19 and G20 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md; #215 F3 and decision 7. Decided 2026-11-30 as Q6 (as recommended). Observer loss sets LifecyclePhase::Failed (index.rs 3263-3268, opened.rs 574-586 at ffe42586) though discovery completed and the data is valid as of its version; an observed open fails on any non-refusal watch error (ENOSPC, EMFILE, kqueue or link-following refusals; opened.rs 713 and 755, watch.rs 303-313). Design: after discovery an observer loss gives ready with stale freshness and a typed issue, an open whose observation cannot start discovers and reports observation unavailable the same way, and failed stays for engine failure. Amends the engine architecture's observation rules when implemented.

## Notes

2026-12-30 (#516 3.4, Q6; PR #519 Review A, A11): Add durable typed ObservationState (Disabled, Starting, Active, Unavailable { cause }) on IndexState separate from LifecyclePhase, Coverage, Freshness, and bounded issues ring so manual refresh() and issue eviction cannot erase lost observation. Classify recoverable backend failures separately from invalid config, poisoning, panic, and fatal discovery; define worker teardown and clean close() after handled loss.

2026-12-31 (Stack #521 Layer 3): Implemented on branch feat/roadmap-3-live-paging-and-changes, PR #523, commit b27a4a9d7. Passed local make check + make cross-lint; awaiting PR #523 CI and merge before closing.
