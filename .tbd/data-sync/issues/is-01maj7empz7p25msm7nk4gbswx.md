---
type: is
id: is-01maj7empz7p25msm7nk4gbswx
title: "Multi-root pool pins a large root to one thread: 2.4x slower than v0.8.0 on uneven roots"
kind: bug
status: in_progress
priority: 0
version: 4
delegate: claude-code@vm
labels:
  - performance
  - campaign-3
dependencies:
  - type: blocks
    target: is-01maj4fz26s5fnxt9k64qvjw8a
parent_id: is-01mah6pkjhjrpks61d78xfdtrg
hold: null
hold_until: null
created_at: 2026-12-23T19:53:33.151Z
updated_at: 2026-12-23T21:24:35.791Z
started_at: 2026-12-23T20:29:14.954Z
---
H222 (#503) run_roots_parallel gives every root workers.scan=1 and analysis=1 whenever count >= pool_workers. Linux 4 vCPU, ext4, busy host, interleaved x5: linux-v6.12 plus 5 small roots, cold default tree: v0.8.0 105.9 ms, stack 257.8 ms (2.43x). exp-248 measured only 520 similar small crates. Fix: the pool attempts each root under a small entry cap; a root over the cap runs on the v0.8.0 sequential full-parallel route.

## Notes

Fixed in 5c80396c, on PR #506. Under independent review; quiet timing still to come.
