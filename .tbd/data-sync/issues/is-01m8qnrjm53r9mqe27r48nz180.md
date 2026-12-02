---
type: is
id: is-01m8qnrjm53r9mqe27r48nz180
title: "Make CI faster: cancel superseded PR runs, cache dependency builds, measured timeouts"
kind: chore
status: closed
priority: 1
version: 4
delegate: claude-code@vm
labels:
  - ci
dependencies:
  - type: blocks
    target: is-01m8qnrrqwjqvbwtt3wcxhkqf4
hold: null
hold_until: null
review: null
created_at: 2026-12-01T02:08:27.268Z
updated_at: 2026-12-02T02:54:09.940Z
started_at: 2026-12-01T02:08:33.371Z
closed_at: 2026-12-02T02:54:09.940Z
close_reason: "Done in PR #237 (merged 6f90fac0) and verified in real CI; follow-ups fdu-9cr0, fdu-ej13, fdu-gc1v, fdu-rxdv, fdu-2pgc, fdu-5amw."
resolution: null
duplicate_of: null
---
Many quick pushes to stacked PR branches each started the full 21-job CI matrix; ci.yml had no concurrency group, so superseded runs held the account's concurrent-job limit and queued new runs for up to an hour (week of 2026-11-30: p95 run wall-clock 62.7 min vs about 12 before; 40% of PR runs superseded before finishing). No job had a timeout and every job compiled from scratch. Branch claude/fdu-ci-fast: PR-only cancel-in-progress concurrency (main never cancelled), Swatinem/rust-cache saved only on push to main with the supply-chain gate accepting only that shape, timeouts at about 3x p95.
