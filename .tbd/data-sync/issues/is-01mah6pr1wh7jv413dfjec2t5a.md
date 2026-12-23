---
type: is
id: is-01mah6pr1wh7jv413dfjec2t5a
title: "Block 4: Solve fdu-j5jh warm per-unit sidecars (HW CRC-32C, zero-copy FileTypeId, byte-keyed by_path, bulk ContentIndex, parallel I/O)"
kind: task
status: closed
priority: 1
version: 4
delegate: antigravity-69bbc30a@spud10.local
labels: []
dependencies: []
parent_id: is-01mah6pkjhjrpks61d78xfdtrg
hold: null
hold_until: null
review: null
created_at: 2026-12-23T10:21:15.705Z
updated_at: 2026-12-23T19:01:45.617Z
started_at: 2026-12-23T13:54:43.489Z
closed_at: 2026-12-23T15:59:18.339Z
close_reason: "PR #500 (23dfb6084) 21/21 CI green and independently reviewed (a3f41888). exp-243 recovered -9.21% wall / -11.60% component / -6.03% RSS on all-units-cache-hit and -11.97% wall / -14.02% component on content-alternating-units; exp-244 cut warm-snapshot-load component -5.42% (-3.83% RSS) and cold-snapshot-save component -11.79%."
resolution: null
duplicate_of: null
---

## Notes

Branch: codex/perf-block-4-crc-cache-join | PR #500 (head 23dfb6084, engine 1e7fe56d4, draft, 21/21 CI green, independently reviewed) | Formal GitHub Stack #505 (layer 5/8). exp-243/exp-244 (H212-H215).
