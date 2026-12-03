---
type: is
id: is-01m8x2g7h1aav08jrmwqmhhwrk
title: Write the four scanners’ first golden fixture expectations
kind: task
status: closed
priority: 2
version: 7
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies:
  - type: blocks
    target: is-01m8qbdg4t3baejwn1a0g76sem
parent_id: is-01m8qbdg4t3baejwn1a0g76sem
hold: null
hold_until: null
review: null
created_at: 2026-12-03T04:27:17.406Z
updated_at: 2026-12-03T08:10:57.027Z
started_at: 2026-12-03T04:30:17.162Z
closed_at: 2026-12-03T08:10:57.026Z
close_reason: "First candidate scanner fixtures are complete across drafts #259, #262, #263 and #265. The final recovery fixtures and Astra follow-up passed Python 3.12 and hosted CI 47060678883. Production replay, byte splits, full facet coverage and surface parity remain implementation acceptance work."
resolution: null
duplicate_of: null
---
Before freezing the shared scanner contract, hand-classify tier 1 fixtures for Python, TypeScript and JavaScript, Rust, and Lean. Establish definition spans, kinds, parentage, overload/repeated-binding semantics, lexical hazards and bounded outcomes. Mark scanner expectations pending until an implementation passes them.

## Notes

Draft #259 contains the seed expectations. Draft #262 adds five lexical cases including separate JavaScript and TSX, 45 candidate entities across nine snapshots, and 23 declaration lookalikes excluded in lexical contexts. Draft #263 pins eight bounds and recovery expectations and runs their consistency checks through the standard Python gate. Finish candidate preapproval recovery and coverage expectations here. The production scanner replays, byte splits, broader facets, and cross-surface parity belong to fdu-7osi and the later language layers, after fdu-zhcm.
