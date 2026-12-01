---
type: is
id: is-01m8qzw5zv1wktvhy5d9s2n4vm
title: "PR #233 F2: a superseded or Retry pass still announces, flapping Fresh to Reconciling to Fresh"
kind: bug
status: closed
priority: 3
version: 4
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qzv9jasvpp1cmd2btgtsqg
hold: null
hold_until: null
created_at: 2026-12-01T05:05:11.163Z
updated_at: 2026-12-01T16:53:04.865Z
started_at: 2026-12-01T05:05:17.118Z
closed_at: 2026-12-01T16:53:04.865Z
close_reason: "Fixed in 19573375 (PR #233); review G confirms, no other caller reads the value."
resolution: null
duplicate_of: null
---
Low. crates/fdu-core/src/index.rs:3967-3982, scan.rs:6329-6337. Skip the announcement when evidence is Retry or the pass is fully superseded; add P4 as a test. Review: https://github.com/jlevy/fdu/pull/233#issuecomment-7300807189

## Notes

Fixed locally in 19573375 (announce_reconcile skips Retry or fully superseded passes; two tests fail without it). Head cbfb599d. NOT PUSHED; close after push and reply.
