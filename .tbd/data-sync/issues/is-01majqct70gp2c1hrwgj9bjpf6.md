---
type: is
id: is-01majqct70gp2c1hrwgj9bjpf6
title: "Classify against .gitignore by bytes: quiet Linux and macOS evidence"
kind: task
status: open
priority: 1
version: 1
labels:
  - performance
  - linux
dependencies: []
parent_id: is-01mah6pkjhjrpks61d78xfdtrg
created_at: 2026-12-24T00:32:10.463Z
updated_at: 2026-12-24T00:32:10.463Z
---
Commits 59629d49, be1c0c15, 2a785708, e1a7d101 on PR #506. Screening: snapshot load of linux-v6.12 167.7 to 50.1 ms, revalidate -43%, --ignored=exclude -39%, JSON -12%, cold code -6 to -11%. Record quiet experiments and replay on macOS.
