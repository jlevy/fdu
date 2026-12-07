---
type: is
id: is-01m98sjdcsy837swrxtsmrh5v3
title: Bound multi-root report memory and preserve Python row operations
kind: bug
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m93nj7aynx7fwbb10yjawjf5
created_at: 2026-12-07T17:42:04.951Z
updated_at: 2026-12-07T17:42:04.951Z
---
Apply the shared tree cap before expanding discarded roots, avoid retaining all roots’ member vectors, allocate estimates and type mix only on request, and retain measured-row hashing, dataclass conversion, and pickling. Document existing Rust and schema changes.
