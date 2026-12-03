---
type: is
id: is-01m8z2rtrn9kh1rpe23amxpp4c
title: Pin CPython layout spans for production scanner replay
kind: task
status: closed
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m8yy71s6mk0ptdf61wqky5f5
hold: null
hold_until: null
review: null
created_at: 2026-12-03T23:10:28.116Z
updated_at: 2026-12-03T23:29:52.791Z
started_at: 2026-12-03T23:19:54.005Z
closed_at: 2026-12-03T23:29:52.790Z
close_reason: Native layout oracle completed and independently reviewed, with all 21 jobs green at the exact head. Production token replay stays in fdu-n2c1.
resolution: null
duplicate_of: null
---
Verify native newline, suite, and EOF spans across LF, CRLF, lone CR and BOM. Include explicit and bracket joins, nested f-strings, tabs, form feed, comments, and native rejection controls. Keep production layout replay in fdu-n2c1.

## Notes

Draft #280 at bc8bd4d110511bc14af6a05ee218bec85f65084b pins 55 CPython layout events. Eighteen local native tests passed. Astra independently checked 660 spans across twelve representations, and confirmed the layout diff stayed identical after merge-up. Production indentation, suite and recovery replay remain in fdu-n2c1. https://github.com/jlevy/fdu/pull/280

All 21 exact-head hosted jobs passed at bc8bd4d1. https://github.com/jlevy/fdu/actions/runs/47225725819
