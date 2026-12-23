---
type: is
id: is-01m8svqvrseeh9016drj2dybxc
title: Recover the warm --analyze all cost of per-unit content sidecars
kind: task
status: open
priority: 2
version: 3
labels: []
dependencies: []
child_order_hints:
  - is-01m8wjw0xkmdjqswafk56h8k15
created_at: 2026-12-01T22:31:24.182Z
updated_at: 2026-12-23T15:59:19.049Z
---
PR #241 (fdu-mla0) stores one content sidecar per analyzer unit. A warm --analyze all run now parses and applies three unit sets instead of one: about +10%, roughly 1-1.3 us per file (M1 Pro, internal SSD, warm page cache: +0.6 ms at 1,265 files, +3.4 ms at 3,200, +6.7 ms at 5,060; review B on #241). It still opens no files. Measure on a large tree and on Linux using the sidecar parse/apply timing counters (FDU_COUNTERS=1), try parsing the unit images concurrently or sharing work across sets, and record each experiment in the performance ledger.

## Notes

macOS M1 Pro warm per-unit sidecar overhead recovered in Campaign 3 Block 4 (PR #500, H212-H215, exp-243, commit 1e7fe56d4 / 23dfb6084): all-units-cache-hit wall -9.21% [-9.34%, -8.16%] / component -11.60% / RSS -6.03%, content-alternating-units wall -11.97% / component -14.02%, single-unit cache hits wall -7.70% to -8.60%. Linux validation queued in Tier 2 (fdu-8d8o).
