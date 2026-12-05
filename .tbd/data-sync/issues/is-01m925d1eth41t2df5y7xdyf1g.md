---
type: is
id: is-01m925d1eth41t2df5y7xdyf1g
title: "Fix #408 A1 native CI trigger for the compiler profile"
kind: bug
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels:
  - structure
dependencies: []
parent_id: is-01m91ydxdd1h8hxz7jkyfmk717
hold: null
hold_until: null
created_at: 2026-12-05T03:54:10.776Z
updated_at: 2026-12-05T03:57:26.720Z
started_at: 2026-12-05T03:57:26.720Z
---
Native frontend workflow invokes the new TypeScript compiler-profile tests but path filters need to cover the module and test themselves. Add the source/test glob and re-run the exact draft gates. Fix is 46f0e41d.
