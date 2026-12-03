---
type: is
id: is-01m8yfewb65e93y2fy4qn1ectx
title: Isolate the private code-counting machine and empty sink
kind: task
status: in_progress
priority: 2
version: 6
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies:
  - type: blocks
    target: is-01m8yffq6bcn9zf4r887f21j6m
  - type: blocks
    target: is-01m8yffqk35b52fx94drgjgccw
  - type: blocks
    target: is-01m8x2g7xndnecanw9j1yazjq7
parent_id: is-01m8x2g7xndnecanw9j1yazjq7
hold: null
hold_until: null
created_at: 2026-12-03T17:32:59.108Z
updated_at: 2026-12-03T17:47:30.152Z
started_at: 2026-12-03T17:33:27.558Z
---
Keep CodeAccumulator concrete. Prove the empty and recording sink produce the same counts across byte splits, bounded windows and established classifier fixtures. Record the committed lexical fragment contract without claiming a complete production token API.

## Notes

Draft #269 at 6de5a87e introduces only the private classifier observation seam and empty sink. Local default and no-default suites each passed 21 tests, including all 16 language types at every byte split. Clippy passed in both configurations. Exact deep review, full gates, timing (fdu-7oxa), and scanner-facing event acceptance (fdu-og5l) are tracked independently. https://github.com/jlevy/fdu/pull/269
