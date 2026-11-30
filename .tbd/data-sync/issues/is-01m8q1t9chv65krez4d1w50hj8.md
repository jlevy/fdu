---
type: is
id: is-01m8q1t9chv65krez4d1w50hj8
title: "Pinned reads phase 1: reports answer from a pinned version"
kind: feature
status: in_progress
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-pinned-reads.md
delegate: claude-code@vm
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
updated_at: 2026-11-30T20:20:00.536Z
started_at: 2026-11-30T20:20:00.536Z
---
Shared copy-on-write chunked arena for opened roots (Owned Vec storage unchanged for detached indexes and the CLI), Index::pin built by exhaustive destructuring (no serving orders, no journal), the copy budget with a wait-for-pins fallback, read() answering Report projections from the pin after releasing the guard, and the capacity pre-pass walking a pin. Tests: arena invariants, report over pin equals report over live index, commit/lookup/page finish while a report is held in its pinned phase, mixed page+report one version, continuation behavior, invariant stress. Measure commit and lookup latency, walk time, writer throughput, pin cost, copies, and heap before and after on 50k and 300k corpora.
