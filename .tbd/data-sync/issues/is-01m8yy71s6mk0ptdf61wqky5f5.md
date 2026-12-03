---
type: is
id: is-01m8yy71s6mk0ptdf61wqky5f5
title: Replay Python logical lines and suites against CPython
kind: task
status: in_progress
priority: 2
version: 6
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8yffqk35b52fx94drgjgccw
parent_id: is-01m8yffqk35b52fx94drgjgccw
child_order_hints:
  - is-01m8z2rtrn9kh1rpe23amxpp4c
hold: null
hold_until: null
created_at: 2026-12-03T21:50:51.172Z
updated_at: 2026-12-03T23:47:14.046Z
started_at: 2026-12-03T23:29:44.028Z
---
Use the verified Python input tokens to distinguish physical newlines from statement boundaries and to emit indentation, dedentation, and EOF closure. Handle bracket continuation, explicit backslash continuation, comments, blank lines, semicolons, and tab and formfeed indentation using bounded working state. Do not treat declarations inside a literal or replacement expression as statement starts.

Replay original byte ranges against the CPython acceptance fixtures through LF, CRLF, lone CR, BOM, missing final newline, and every byte split. Verify the malformed grouping and module recovery cases separately and report lost context before making further structure claims. Keep entity recognition and output comparisons in fdu-7osi.

## Notes

The bounded token prerequisite fdu-d7zo is complete. Draft #280 supplies the verified 55-span native layout oracle. The next implementation carries the pre-transition lexical mode into physical newline observation so the layout stage can distinguish statement breaks from ordinary string and replacement-field newlines. https://github.com/jlevy/fdu/pull/280

Draft #283 at d395c2bdf501659e6116fe59ed03657bb20b38b9 adds the observer-only pre-recovery physical newline mode. Exact CI passed all 21 jobs, including both new Rust tests on Linux arm64. They check every byte split, three windows, original ending bytes, EOF silence and empty-sink count equality. The next layout step consumes those observations to emit logical newlines, indentation and dedents. https://github.com/jlevy/fdu/actions/runs/47228855093
