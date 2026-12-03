---
type: is
id: is-01m8z2rtrn9kh1rpe23amxpp4c
title: Pin CPython layout spans for production scanner replay
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m8yy71s6mk0ptdf61wqky5f5
hold: null
hold_until: null
created_at: 2026-12-03T23:10:28.116Z
updated_at: 2026-12-03T23:19:54.006Z
started_at: 2026-12-03T23:19:54.005Z
---
Verify native newline, suite, and EOF spans across LF, CRLF, lone CR and BOM. Include explicit and bracket joins, nested f-strings, tabs, form feed, comments, and native rejection controls. Keep production layout replay in fdu-n2c1.
