---
type: is
id: is-01m8qaqjbhfwx2rs3bcv7990kp
title: Observation degrades instead of failing (decision 7)
kind: task
status: open
priority: 2
version: 8
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: null
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T22:55:39.889Z
updated_at: 2026-12-30T15:53:50.970Z
started_at: 2026-12-01T02:02:31.243Z
---
Gaps G19 and G20 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md; #215 F3 and decision 7. Decided 2026-11-30 as Q6 (as recommended). Observer loss sets LifecyclePhase::Failed (index.rs 3263-3268, opened.rs 574-586 at ffe42586) though discovery completed and the data is valid as of its version; an observed open fails on any non-refusal watch error (ENOSPC, EMFILE, kqueue or link-following refusals; opened.rs 713 and 755, watch.rs 303-313). Design: after discovery an observer loss gives ready with stale freshness and a typed issue, an open whose observation cannot start discovers and reports observation unavailable the same way, and failed stays for engine failure. Amends the engine architecture's observation rules when implemented.

## Notes

2026-12-30 (#516 Track A 3.4, Q6): Unblocked (fdu-o7xt / #242 marked IssueKind #[non_exhaustive] with IssueKind::ALL in 0.7.0). Verified on v0.8.1: opened.rs propagates Watcher::for_scope(...)? errors out of open() and index.rs ObservationTransition::Failed sets LifecyclePhase::Failed. Decouple observer health from index health: degrade to Ready + Stale/Partial + ObservationGap issue and emit change transition while keeping reads and refresh() working.
