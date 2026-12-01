---
type: is
id: is-01m8qrb437sxrnepppbx1p2pps
title: "CI: cancel superseded PR runs, cache dependency builds, time out hangs"
kind: task
status: in_progress
priority: 1
version: 3
delegate: claude-code@vm
labels:
  - ci
dependencies: []
hold: null
hold_until: null
created_at: 2026-12-01T02:53:32.135Z
updated_at: 2026-12-01T03:38:24.303Z
started_at: 2026-12-01T02:53:35.798Z
---
Make fdu CI fast and consistent (maintainer request). Quick pushes to stacked PR
branches each started the full matrix, macOS and Windows included; ci.yml had no
concurrency group, so superseded runs kept running and queued new ones for up to an
hour on 2026-12-01; every job compiled from scratch.

Branch claude/fdu-ci-fast:
- workflow concurrency group in ci.yml and path-independence.yml; cancel-in-progress
  only for pull_request events, never on main, never in release.yml
- Swatinem/rust-cache v2.9.3 (signed, 2026-10-20) on compiling jobs; saves only on a
  push to main, no ~/.cargo/bin, no workspace crates; supply-chain check refuses any
  other step shape
- timeout-minutes on every job from recorded p95 durations
- AGENTS.md "CI Runs and Caches" note

Follow-ups: whichever of this PR and #236 lands second adds timeout-minutes to
sdist-newer-rust (recorded 1.5 min per leg, so 10 by the same rule); after the first
push to main, measure cache restore and save times and the Actions cache total
against the repository limit.

## Notes

Draft PR https://github.com/jlevy/fdu/pull/237 (head 836f9df2, branch claude/fdu-ci-fast). make check passed locally on 836f9df2 (2,216 s). Stays open until the PR merges. After merge: measure cache restore/save times and the Actions cache total; add timeout-minutes to sdist-newer-rust when #236 and this PR are both in; find why supply-chain job 142080273427 (run 46484488539, PR #219) hung for 6 hours.
