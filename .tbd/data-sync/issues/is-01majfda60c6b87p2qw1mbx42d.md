---
type: is
id: is-01majfda60c6b87p2qw1mbx42d
title: "Graph extraction peak memory is up to 2.7x v0.8.0's: bound it without losing the speed"
kind: bug
status: closed
priority: 1
version: 4
labels:
  - performance
dependencies: []
parent_id: is-01mah6pkjhjrpks61d78xfdtrg
review: null
created_at: 2026-12-23T22:12:38.208Z
updated_at: 2026-12-24T18:59:33.037Z
closed_at: 2026-12-24T18:59:33.037Z
close_reason: "Shipped in fdu 0.8.1 (commit 49e64a57c, tag v0.8.1, Stack #505 #496-#511 + PRs #514/#515; verified on crates.io, PyPI, docs.rs, and GitHub Release)"
resolution: null
duplicate_of: null
---
Parallel extractor from PR #499. fdu-source: 43.7 to 109.9 MiB on Linux, 48.7 to 131.8 on macOS (exp-241). Find where the memory goes (allocator reset policy, per-worker arenas, window of finished results) and bound it.

## Notes

Bounded in #506 (9a3ec43b, 1a1a9623: 128-file / 4 MiB window, 256 KiB per-extra-worker parse allowance, per-file proc_macro2 span cleanup) and verified on both quiet Linux (exp-252: 87 vs 45 MiB; exp-257: 335 -> ~360 MiB) and 10-CPU M1 Pro macOS (exp-260: 112.4 probe / 116.8 CLI vs 48.4 / 52.5 MiB on 8 workers; exp-261: 424.6 MiB vs 316.8 MiB v0.8.0, down 84.1 MiB from Block 3 exp-242 508.7 MiB). Documented in platform-tuning.md (#510). Awaiting final maintainer merge sign-off on Stack #505.
