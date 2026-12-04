---
type: is
id: is-01m910bhsqyfthqjezdr055zpx
title: Stream and verify a retained Python class graph from one capture
kind: task
status: closed
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8x2dmek62mj5pkmafe1yxtb
hold: null
hold_until: null
review: null
created_at: 2026-12-04T17:06:44.662Z
updated_at: 2026-12-04T17:40:47.264Z
started_at: 2026-12-04T17:06:46.137Z
closed_at: 2026-12-04T17:40:47.263Z
close_reason: null
resolution: null
duplicate_of: null
---
Use the real retained Index and actual report file keys to emit fdu.graph/1 JSON Lines for the test-only cohort scope of Python classes owned by the file. Validate stream shape, metadata ancestry, original class anchors, exact report membership and terminal summary on the complete pinned FDU and Metabrowser sources. Preserve bounded output and keep public API activation behind production design review.

## Notes

Draft #355 at 9b620234 in formal continuation stack #357. Both exact-head independent reviews report no findings and all 23 hosted checks passed. The private writer joins every report file and 1,410 class nodes to 450 pinned originals. Public graph work remains tracked independently.
