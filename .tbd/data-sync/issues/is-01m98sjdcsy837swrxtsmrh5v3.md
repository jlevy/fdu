---
type: is
id: is-01m98sjdcsy837swrxtsmrh5v3
title: Bound multi-root report memory and preserve Python row operations
kind: bug
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m93nj7aynx7fwbb10yjawjf5
hold: null
hold_until: null
created_at: 2026-12-07T17:42:04.951Z
updated_at: 2026-12-07T17:45:16.044Z
started_at: 2026-12-07T17:45:16.044Z
---
Apply the shared tree cap before expanding discarded roots, avoid retaining all roots’ member vectors, allocate estimates and type mix only on request, and retain measured-row hashing, dataclass conversion, and pickling. Document existing Rust and schema changes.
