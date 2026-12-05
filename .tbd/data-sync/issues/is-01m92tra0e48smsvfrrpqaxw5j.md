---
type: is
id: is-01m92tra0e48smsvfrrpqaxw5j
title: Retain replayable raw tool-comparison observations
kind: task
status: in_progress
priority: 1
version: 8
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
created_at: 2026-12-05T10:07:20.076Z
updated_at: 2026-12-05T11:39:34.273Z
started_at: 2026-12-05T10:07:22.043Z
---
Add an opt-in capture path to the existing paired timing runner. Preserve byte-exact stdout/stderr, native wait counters, setup versus measured order, and scoped resource availability before validation can replace invalid metrics. Seal privately retained artifacts against the unchanged fdu-tool-comparison-v3 report. Retain partial evidence on interrupted runs without treating it as a verified complete artifact. Keep timing and host-pressure boundaries unchanged. Ledger validation and acceptance are a separate follow-up.

## Notes

Draft #441 in formal stack #357. Complete local gate passed producer commit b986d3fb. Latest head 035a7cb7 adds bounded capture, 81 focused tests and claim-scope evidence while preserving the redacted v3 document. Exact-read smoke retained eight private invocations; independent structural verifier staged in fdu-0aqo. Controlled-host and ledger acceptance remain separate.
