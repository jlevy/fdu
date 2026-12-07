---
type: is
id: is-01m98tj67mb389zrq6fcktjs10
title: Keep npm lifecycle enforcement within actual option boundaries
kind: bug
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m93nj7aynx7fwbb10yjawjf5
hold: null
hold_until: null
review: null
created_at: 2026-12-07T17:59:26.176Z
updated_at: 2026-12-07T22:41:35.303Z
started_at: 2026-12-07T18:00:50.724Z
closed_at: 2026-12-07T22:41:35.303Z
close_reason: "Stabilized in draft PR #486 (59922b572 + 6ca65fe60, head 5f83e8928, independent Review B APPROVE #issuecomment-7494325329 and round 2 #issuecomment-7494554931); fixed --/--- terminator regression, recursive nopt = splicing, fail-closed unrecognized-flag tracking, nopt boolean/negation syntax, cmd-list aliases, shell tokenization, POSIX line continuations, and ANSI-C/localized quoting (70/70 supply-chain tests, 0 bypasses across 6,030-case nopt fuzzer, 23/23 non-RustSec CI on #486, 27/27 CI on #487)."
resolution: null
duplicate_of: null
---
Fresh review of #469 found that the workflow checker treats positional arguments as active npm flags. Respect the option terminator and recognized option operands. Current reviewed workflow invocations explicitly disable scripts.
