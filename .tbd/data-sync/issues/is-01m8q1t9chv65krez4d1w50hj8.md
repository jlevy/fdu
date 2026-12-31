---
type: is
id: is-01m8q1t9chv65krez4d1w50hj8
title: "Pinned reads phase 1: reports answer from a pinned version"
kind: feature
status: in_progress
priority: 1
version: 12
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: antigravity-7b791e1d@spud10
labels:
  - concurrency
dependencies:
  - type: blocks
    target: is-01m8q1ta5mbbd2er693xgwrdex
  - type: blocks
    target: is-01m8q1tb0ce7hwzwzk1svfbcqv
  - type: blocks
    target: is-01m8qk33bvs13v62xw4xvdvdng
parent_id: is-01m8q1t083167h6gfxpj45rm8b
hold: null
hold_until: null
created_at: 2026-11-30T20:19:51.824Z
updated_at: 2026-12-31T11:02:49.027Z
started_at: 2026-11-30T20:20:00.536Z
---
Shared copy-on-write chunked arena for opened roots (Owned Vec storage unchanged for detached indexes and the CLI), Index::pin built by exhaustive destructuring (no serving orders, no journal), the copy budget with a wait-for-pins fallback, read() answering Report projections from the pin after releasing the guard, and the capacity pre-pass walking a pin. Tests: arena invariants, report over pin equals report over live index, commit/lookup/page finish while a report is held in its pinned phase, mixed page+report one version, continuation behavior, invariant stress. Measure commit and lookup latency, walk time, writer throughput, pin cost, copies, and heap before and after on 50k and 300k corpora.

## Notes

2026-12-30 (#516 1.1; PR #519 Review A, A4): Rebuild cleanly on v0.8.1 #501 96-byte Slot + lazy unignored roll-ups. State measurable normal-load guarantee and explicit pressure policy (prefer bounding concurrent pins/expensive reads; if writers wait, reserve before mutation, release locks needed by readers/pin-drop/close, support cancellation). Charge transitive bytes across concurrent versions (Slot + names + DirectoryEntry + child maps + ExtTallyMap + ControlTable + interners). Account for 1M-row Flat/Aggregate guard holds (pulling shallow sharing / pinned pages forward if measured contention requires it); keep one read-only query interface and off-lock live capacity observation over a pinned mount list.

2026-12-31: Implemented on branch feat/roadmap-4-pinned-reads (GitHub Stack #521, PR #524, commit 32058db6f, CI 21/21 GREEN). Left open until PR #524 merges.
