---
type: is
id: is-01majqct70gp2c1hrwgj9bjpf6
title: "Classify against .gitignore by bytes: quiet Linux and macOS evidence"
kind: task
status: closed
priority: 1
version: 3
delegate: antigravity-69bbc30a@spud10.local
labels:
  - performance
  - linux
dependencies: []
parent_id: is-01mah6pkjhjrpks61d78xfdtrg
hold: null
hold_until: null
review: null
created_at: 2026-12-24T00:32:10.463Z
updated_at: 2026-12-24T15:30:37.615Z
started_at: 2026-12-24T15:30:29.433Z
closed_at: 2026-12-24T15:30:37.615Z
close_reason: "Validated end-to-end against v0.8.0 on quiet Linux (exp-249..exp-251 in #506) and M1 Pro macOS (exp-258, exp-259, and evidence/exp-262/macos-cli-shapes.txt in #510: linux-v6.12 --ignored=exclude -40.90%, warm code -33.69%, real-file JSON/JSONL/YAML -13.2% to -16.8%, cold code -7.6%)."
resolution: null
duplicate_of: null
---
Commits 59629d49, be1c0c15, 2a785708, e1a7d101 on PR #506. Screening: snapshot load of linux-v6.12 167.7 to 50.1 ms, revalidate -43%, --ignored=exclude -39%, JSON -12%, cold code -6 to -11%. Record quiet experiments and replay on macOS.
