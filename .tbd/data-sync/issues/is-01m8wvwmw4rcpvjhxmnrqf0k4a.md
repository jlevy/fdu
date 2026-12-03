---
type: is
id: is-01m8wvwmw4rcpvjhxmnrqf0k4a
title: Verify the draft graph export across records
kind: task
status: closed
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies:
  - type: blocks
    target: is-01m8x2dmek62mj5pkmafe1yxtb
parent_id: is-01m8we1wqjwbpnvgrd0px7eeqf
hold: null
hold_until: null
review: null
created_at: 2026-12-03T02:31:44.259Z
updated_at: 2026-12-03T04:25:52.337Z
started_at: 2026-12-03T02:32:04.326Z
closed_at: 2026-12-03T02:47:41.255Z
close_reason: "Graph verifier draft #255 at ad550c60 passed standard CI (47021027141). Astra Review A approved. Twelve focused tests and independent topology, partial-result, and streaming-memory probes passed. The public graph schema decisions and scanner implementation remain in their existing open beads."
resolution: null
duplicate_of: null
---
Add an executable JSON and JSON Lines acceptance probe for the draft fdu.graph/1 export. Verify framing, reference ownership and counts after structural schema validation. Exercise acceptance and failure cases through the regular Python gate.
