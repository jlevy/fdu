---
type: is
id: is-01m92tra0e48smsvfrrpqaxw5j
title: Retain replayable raw tool-comparison observations
kind: task
status: closed
priority: 1
version: 10
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01m92xdp5n6648f8c33xhrhycm
parent_id: is-01m92q45b2jm26yjbt08ra78sm
child_order_hints:
  - is-01m92ybqw5sbkv8h29mpd7zv3p
  - is-01m92yybevnwhv61fcm40yhtk6
  - is-01m9301632yxf40bhsng2m4b6f
  - is-01m93016g2w1shstvch7002zqs
hold: null
hold_until: null
review: null
created_at: 2026-12-05T10:07:20.076Z
updated_at: 2026-12-05T17:47:10.031Z
started_at: 2026-12-05T10:07:22.043Z
closed_at: 2026-12-05T17:47:10.030Z
close_reason: "Scoped capture landed in the formal draft stack via PR #441. Full local and hosted checks passed, and independent Astra follow-up approved the fixed findings. Offline replay and controlled performance remain in their own beads."
resolution: null
duplicate_of: null
---
Add an opt-in capture path to the existing paired timing runner. Preserve byte-exact stdout/stderr, native wait counters, setup versus measured order, and scoped resource availability before validation can replace invalid metrics. Seal privately retained artifacts against the unchanged fdu-tool-comparison-v3 report. Retain partial evidence on interrupted runs without treating it as a verified complete artifact. Keep timing and host-pressure boundaries unchanged. Ledger validation and acceptance are a separate follow-up.

## Notes

PR #441 exact db10c7ed has 23 applicable hosted successes, full local make check, and Astra F approval after D1/E1. Capture is optional, bounded, and uses private directory-relative file publication and regular-file validation. In the latest smoke, offline replay independently checked eight invocations and both executable hashes. The historical findings stay in the children until their marked disposition replies are posted.
