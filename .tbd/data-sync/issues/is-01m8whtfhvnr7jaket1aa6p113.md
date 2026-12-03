---
type: is
id: is-01m8whtfhvnr7jaket1aa6p113
title: Make the planned content request and result types extensible before scanners
kind: task
status: closed
priority: 2
version: 7
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
delegate: codex@spud10
labels: []
dependencies:
  - type: blocks
    target: is-01m8q1w4q81cxzr1g2532p2ct0
  - type: blocks
    target: is-01m8qbdg4t3baejwn1a0g76sem
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
child_order_hints:
  - is-01m8wje58aan7fbbskevjfyjyy
hold: null
hold_until: null
review: null
created_at: 2026-12-02T23:35:47.514Z
updated_at: 2026-12-03T17:45:48.195Z
started_at: 2026-12-02T23:36:20.269Z
closed_at: 2026-12-03T17:45:48.194Z
close_reason: "Content API transition implemented in draft #254 at 70254d0e, completed Astra Review C with no findings, and passed all 21 exact-head hosted jobs (47027110382). Draft landing remains a separate stack decision. https://github.com/jlevy/fdu/pull/254#issuecomment-7366600115"
resolution: null
duplicate_of: null
---
Complete the content-side Rust type transition planned before scanner framework implementation. Add non-exhaustive boundaries to the named types, keep request construction easy, migrate repository consumers, and confirm that CLI/Python answers and persisted formats stay identical. Stack a focused draft above the row-metrics layer.

## Notes

Draft PR #254 is formally stacked above #247. Initial Astra review A (https://github.com/jlevy/fdu/pull/254#issuecomment-7362409944) found an external performance example still matching the newly non-exhaustive coverage enum. Fixed in 34d6c2c0 by moving the same labels to the enum, used by the example and report writer. Exact hosted recheck 46997663370. This is an API prerequisite; design approval, analyzers and graph emission stay in their own work.
