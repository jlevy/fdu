---
type: is
id: is-01maj648tc0v396bbfr7x0e0re
title: "Run the Linux host gate and correctness runbook on Stack #505's final head"
kind: task
status: closed
priority: 1
version: 4
delegate: claude-code@vm
labels:
  - performance
  - campaign-3
  - linux
dependencies:
  - type: blocks
    target: is-01maj4fz26s5fnxt9k64qvjw8a
parent_id: is-01mah6pkjhjrpks61d78xfdtrg
hold: null
hold_until: null
review: null
created_at: 2026-12-23T19:30:24.716Z
updated_at: 2026-12-24T13:00:13.114Z
started_at: 2026-12-23T19:30:32.213Z
closed_at: 2026-12-24T13:00:13.114Z
close_reason: "Gate passed at f7dbdc80; results on PR #506. supply-chain and npm audit signatures ran in CI, green."
resolution: null
duplicate_of: null
---
linux-host-gate.md requires this before merging PRs that change what a walk records, serving routes, or snapshot contents; Blocks 4-6 (#500, #501, #503) do. No PR in Stack #505 records a run as of 2026-12-23. Running at eabdadd93 on a Linux x86_64 VM (kernel 6.18, ext4), unprivileged with no FDU_TEST_ALLOW_* waivers, plus the automount tests as root. Post the result on the PRs at the head it ran before fdu-8cz0.
