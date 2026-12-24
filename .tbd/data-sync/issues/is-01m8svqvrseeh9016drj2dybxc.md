---
type: is
id: is-01m8svqvrseeh9016drj2dybxc
title: Recover the warm --analyze all cost of per-unit content sidecars
kind: task
status: closed
priority: 2
version: 5
labels: []
dependencies: []
child_order_hints:
  - is-01m8wjw0xkmdjqswafk56h8k15
review: null
created_at: 2026-12-01T22:31:24.182Z
updated_at: 2026-12-24T18:59:33.051Z
closed_at: 2026-12-24T18:59:33.051Z
close_reason: "Shipped in fdu 0.8.1 (commit 49e64a57c, tag v0.8.1, Stack #505 #496-#511 + PRs #514/#515; verified on crates.io, PyPI, docs.rs, and GitHub Release)"
resolution: null
duplicate_of: null
---
PR #241 (fdu-mla0) stores one content sidecar per analyzer unit. A warm --analyze all run now parses and applies three unit sets instead of one: about +10%, roughly 1-1.3 us per file (M1 Pro, internal SSD, warm page cache: +0.6 ms at 1,265 files, +3.4 ms at 3,200, +6.7 ms at 5,060; review B on #241). It still opens no files. Measure on a large tree and on Linux using the sidecar parse/apply timing counters (FDU_COUNTERS=1), try parsing the unit images concurrently or sharing work across sets, and record each experiment in the performance ledger.

## Notes

macOS M1 Pro warm per-unit sidecar overhead recovered in Campaign 3 Block 4 (PR #500, H212-H215, exp-243, 1e7fe56d4) and Block 5 (PR #501, H216-H219, exp-246, a2e154b00): cumulative ~16% wall and ~19% RSS reduction. Linux confirmation queued in Tier 2 Phase A (fdu-39qp, Step A.2.3 + Step A.3 FDU_COUNTERS=1 --no-oracle check in docs/project/guides/performance-tier-2-linux-handoff.md); close once Linux confirms recovery.
