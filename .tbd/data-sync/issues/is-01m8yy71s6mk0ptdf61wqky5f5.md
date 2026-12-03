---
type: is
id: is-01m8yy71s6mk0ptdf61wqky5f5
title: Replay Python logical lines and suites against CPython
kind: task
status: open
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8yffqk35b52fx94drgjgccw
parent_id: is-01m8yffqk35b52fx94drgjgccw
created_at: 2026-12-03T21:50:51.172Z
updated_at: 2026-12-03T21:50:51.796Z
---
Use the verified Python input tokens to distinguish physical newlines from statement boundaries and to emit indentation, dedentation, and EOF closure. Handle bracket continuation, explicit backslash continuation, comments, blank lines, semicolons, and tab and formfeed indentation using bounded working state. Do not treat declarations inside a literal or replacement expression as statement starts.

Replay original byte ranges against the CPython acceptance fixtures through LF, CRLF, lone CR, BOM, missing final newline, and every byte split. Verify the malformed grouping and module recovery cases separately and report lost context before making further structure claims. Keep entity recognition and output comparisons in fdu-7osi.
