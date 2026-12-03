---
type: is
id: is-01m8x2g7h1aav08jrmwqmhhwrk
title: Write the four scanners’ first golden fixture expectations
kind: task
status: in_progress
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies:
  - type: blocks
    target: is-01m8qbdg4t3baejwn1a0g76sem
parent_id: is-01m8qbdg4t3baejwn1a0g76sem
hold: null
hold_until: null
created_at: 2026-12-03T04:27:17.406Z
updated_at: 2026-12-03T05:58:35.523Z
started_at: 2026-12-03T04:30:17.162Z
---
Before freezing the shared scanner contract, hand-classify tier 1 fixtures for Python, TypeScript and JavaScript, Rust, and Lean. Establish definition spans, kinds, parentage, overload/repeated-binding semantics, lexical hazards and bounded outcomes. Mark scanner expectations pending until an implementation passes them.

## Notes

Initial four-language expectations are in draft #259. Draft #262 adds five lexical cases, including separate JavaScript and TSX, and deliberate false-declaration exclusions around nested comments and templates. Draft #263 adds eight bounds and recovery expectations and runs the shared consistency checks through the standard Python gate. Keep the fixture prerequisite open for the remaining recovery and production scanner replay, including byte splits, broader facet coverage, and parity.
