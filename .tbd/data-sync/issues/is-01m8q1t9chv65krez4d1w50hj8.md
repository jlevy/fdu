---
type: is
id: is-01m8q1t9chv65krez4d1w50hj8
title: "Pinned reads phase 1: reports answer from a pinned version"
kind: feature
status: open
priority: 1
version: 8
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: null
labels:
  - concurrency
dependencies:
  - type: blocks
    target: is-01m8q1ta5mbbd2er693xgwrdex
  - type: blocks
    target: is-01m8q1tb0ce7hwzwzk1svfbcqv
parent_id: is-01m8q1t083167h6gfxpj45rm8b
hold: null
hold_until: null
created_at: 2026-11-30T20:19:51.824Z
updated_at: 2026-12-30T15:53:26.162Z
started_at: 2026-11-30T20:20:00.536Z
---
Shared copy-on-write chunked arena for opened roots (Owned Vec storage unchanged for detached indexes and the CLI), Index::pin built by exhaustive destructuring (no serving orders, no journal), the copy budget with a wait-for-pins fallback, read() answering Report projections from the pin after releasing the guard, and the capacity pre-pass walking a pin. Tests: arena invariants, report over pin equals report over live index, commit/lookup/page finish while a report is held in its pinned phase, mixed page+report one version, continuation behavior, invariant stress. Measure commit and lookup latency, walk time, writer throughput, pin cost, copies, and heap before and after on 50k and 300k corpora.

## Notes

2026-12-30 (#516 Track A 1.1): Cleared stale delegate claude-code@vm and reset to open. Legacy WIP branch claude/wip-wt-fdu-lock is ~1,390 commits behind v0.8.1 and predates #501 (96-byte Slot, lazy unignored InternedPartitionRollUp, inline ExtTallyMap). Rebuild cleanly on main: Arena<Slot> (Owned Vec for detached/CLI, chunked CoW SharedArena with copy budget for OpenedIndex), Index::pin() -> PinnedIndex, and lock-free Report + observe_report_capacity evaluation in opened/read.rs (also resolving fdu-5ao5 version skew).
