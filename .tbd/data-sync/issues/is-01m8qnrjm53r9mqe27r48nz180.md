---
type: is
id: is-01m8qnrjm53r9mqe27r48nz180
title: "Make CI faster: cancel superseded PR runs, cache dependency builds, measured timeouts"
kind: chore
status: in_progress
priority: 1
version: 3
delegate: claude-code@vm
labels:
  - ci
dependencies:
  - type: blocks
    target: is-01m8qnrrqwjqvbwtt3wcxhkqf4
hold: null
hold_until: null
created_at: 2026-12-01T02:08:27.268Z
updated_at: 2026-12-01T02:08:33.532Z
started_at: 2026-12-01T02:08:33.371Z
---
Many quick pushes to stacked PR branches each started the full 21-job CI matrix; ci.yml had no concurrency group, so superseded runs held the account's concurrent-job limit and queued new runs for up to an hour (week of 2026-11-30: p95 run wall-clock 62.7 min vs about 12 before; 40% of PR runs superseded before finishing). No job had a timeout and every job compiled from scratch. Branch claude/fdu-ci-fast: PR-only cancel-in-progress concurrency (main never cancelled), Swatinem/rust-cache saved only on push to main with the supply-chain gate accepting only that shape, timeouts at about 3x p95.
