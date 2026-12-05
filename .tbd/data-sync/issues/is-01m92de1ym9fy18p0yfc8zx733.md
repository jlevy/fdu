---
type: is
id: is-01m92de1ym9fy18p0yfc8zx733
title: Validate nearest lexical owners in explicit Python declarations
kind: bug
status: in_progress
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m92b5wm1amhnh7vq3n33vfaw
hold: null
hold_until: null
created_at: 2026-12-05T06:14:32.659Z
updated_at: 2026-12-05T06:31:21.386Z
started_at: 2026-12-05T06:20:54.844Z
---
Current provider admission checks that a claimed owner interval encloses the child, but allows missing parent or a nonnearest outer owner. Require nearest lexical owner and noncrossing authored declaration ranges where the contract permits, preserve proper nested siblings and use trusted CPython over real corpora. A graph must not declare an incorrect containment edge complete.

## Notes

Draft #425 fedff3ad adds an ordered scope stack to verify nearest owners and refuse crossing declarations. All 11 focused retained Python tests passed on macOS with verified external scratch. Original-corpus proof and exact hosted review still pending.
