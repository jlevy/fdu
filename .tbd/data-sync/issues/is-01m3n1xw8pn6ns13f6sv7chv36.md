---
type: is
id: is-01m3n1xw8pn6ns13f6sv7chv36
title: "H170: per-worker transient summary fold without per-entry owned paths crossing threads"
kind: task
status: open
priority: 2
version: 2
spec_path: docs/project/research/research-2026-09-28-pdu-and-the-linux-peer-gap.md
labels:
  - performance
  - linux
  - experiment
dependencies: []
parent_id: is-01m3mvdz2891yheyemx49gzm6j
created_at: 2026-09-28T22:24:51.478Z
updated_at: 2026-12-23T19:02:17.069Z
---
jemalloc screen: --no-controls summary 1.21 -> 1.01 s on balanced-1m, so ~0.2 s is allocator traffic even with no index. Not H85's 20% bar. Registry row in docs/project/guides/performance-loop.md; mechanism and pre-registration in the pdu brief.

## Notes

Campaign 3 Tier 2 Phase C Priority 3 (docs/project/guides/performance-tier-2-linux-handoff.md#5-phase-c--linux-only-optimization-queue-1-hour-blocks-h224): fold summary tallies per worker on Linux transient summary (--no-controls aggregate-summary on linux-v6.12 and linux-balanced-1m) after Phase A (fdu-39qp).
