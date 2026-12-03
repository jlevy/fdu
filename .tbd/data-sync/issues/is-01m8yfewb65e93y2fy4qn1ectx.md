---
type: is
id: is-01m8yfewb65e93y2fy4qn1ectx
title: Isolate the private code-counting machine and empty sink
kind: task
status: closed
priority: 2
version: 7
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
review: null
created_at: 2026-12-03T17:32:59.108Z
updated_at: 2026-12-03T18:15:34.348Z
started_at: 2026-12-03T17:33:27.558Z
closed_at: 2026-12-03T18:15:34.347Z
close_reason: "The private counting machine in #269 at 245e4f26 passed all 21 hosted CI jobs (47167900569) and Astra Review B. Scoped default and no-default suites each passed 21 tests. Timings remain fdu-7oxa and production scanner-facing events remain fdu-og5l. https://github.com/jlevy/fdu/pull/269#issuecomment-7387526164"
resolution: null
duplicate_of: null
---
Keep CodeAccumulator concrete. Prove the empty and recording sink produce the same counts across byte splits, bounded windows and established classifier fixtures. Record the committed lexical fragment contract without claiming a complete production token API.

## Notes

Draft #269 at 6de5a87e introduces only the private classifier observation seam and empty sink. Local default and no-default suites each passed 21 tests, including all 16 language types at every byte split. Clippy passed in both configurations. Exact deep review, full gates, timing (fdu-7oxa), and scanner-facing event acceptance (fdu-og5l) are tracked independently. https://github.com/jlevy/fdu/pull/269
