---
type: is
id: is-01kzg4akvjfp8s9h0a1vs7h1c4
title: "Index concurrency: single-writer RwLock, escalate only on measured contention"
kind: task
status: in_progress
priority: 2
version: 9
spec_path: docs/project/specs/active/plan-2026-08-08-fdu-phase-1.md
delegate: claude-code@vm
labels:
  - concurrency
  - performance
dependencies:
  - type: blocks
    target: is-01kzg4c6h9v2dzand7t090p278
parent_id: is-01kzg48ekn4sm0azybr010qgmn
hold: null
hold_until: null
created_at: 2026-08-08T07:27:46.546Z
updated_at: 2026-11-30T21:00:00.906Z
started_at: 2026-11-30T21:00:00.906Z
---
Retain the phase-1 single-writer model behind the sealed IndexHandle boundary, initially using the current std::sync::RwLock. Writes are intended to be short O(depth) delta applications; reads consume precomputed roll-up state. Do not introduce parking_lot, arc-swap, epochs, sharding, or another synchronization dependency by assertion. First implement the guard-free API and common performance probe, then measure reader latency, writer wait/progress, throughput, and starvation under representative watch churn, wide-directory reconciliation, and snapshot capture. Report distribution and workload details, not only averages. Correctness remains owned by fdu-gd6n; this bead answers whether contention justifies a redesign. The cold-path walker builds before sharing and needs no index lock. Any change in primitive must preserve Delta-only mutation, typed poison/panic behavior, callback-after-unlock, and the same deterministic concurrency suite, and must pass supply-chain review before adding a dependency.

## Notes

fdu-s7wr and fdu-gd6n are complete: the RwLock is sealed behind focused owned operations, with deterministic correctness and typed poison evidence. Keep std::sync::RwLock.

2026-11-30: contention measured (two independent reviews, then natively with crates/fdu-core/examples/read_guard_probe.rs on 51k and 301k synthetic trees). An opened read holds the read guard for its whole walk, so a one-file commit waits out every walking report: median 820 ms at 51k and 3.6 s at 301k behind a navigation-shaped bundle (idle: 0.06 ms), lookup p95 884 ms and 4.3 s, and a writer committing flat out slows 279x and 728x. That justifies a change; it is designed in docs/project/specs/active/plan-2026-11-30-fdu-pinned-reads.md (epic fdu-dmcv): pinned versions by structural sharing, with std Arc only, no new dependency or primitive, Delta-only mutation and typed poison unchanged. Phase 1 is fdu-p7q1.
