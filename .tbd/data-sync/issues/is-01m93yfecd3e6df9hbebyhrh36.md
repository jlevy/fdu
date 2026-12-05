---
type: is
id: is-01m93yfecd3e6df9hbebyhrh36
title: "PR #453 A2: Bind Lean replay to the exact verified input bytes"
kind: bug
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m93x78cs9sd34tes8wf9pped
hold: null
hold_until: null
review: null
created_at: 2026-12-05T20:31:38.379Z
updated_at: 2026-12-05T22:44:35.621Z
started_at: 2026-12-05T20:32:27.601Z
closed_at: 2026-12-05T22:44:35.621Z
close_reason: "Lean declaration order and persistent input provenance repairs confirmed independently at #453 current 19d06076; exact full make check and successful current general, Lean, and native workflows. Marked owner A disposition published."
resolution: null
duplicate_of: null
---
The initial comparator rereads the native receipt only after running the observer when computing its output hash. A change after validation could publish digest provenance for bytes that were never compared. Bind the report to the actual reference bytes parsed and reject changes to those bytes, the source files, or FDU test executable across invocation. Add a committed drift control.
