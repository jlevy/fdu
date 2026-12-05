---
type: is
id: is-01m92a7q0n4gh6tb1kryjgrsbz
title: Stream the prepared metadata graph in both wire encodings
kind: task
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels:
  - structure
dependencies: []
parent_id: is-01m8x2dmek62mj5pkmafe1yxtb
hold: null
hold_until: null
created_at: 2026-12-05T05:18:39.124Z
updated_at: 2026-12-05T05:18:49.131Z
started_at: 2026-12-05T05:18:49.130Z
---
Move the graph record envelope out of the test probe into the engine. Prove a metadata-only document and stream over the immutable prepared inventory, using one opaque capture identifier, lossless root and file keys, real captured completeness and provenance, and a terminal summary. Stop on a failed sink. Keep source producers and public CLI and Python wiring separate.
