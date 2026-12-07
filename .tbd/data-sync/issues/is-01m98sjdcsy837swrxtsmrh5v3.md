---
type: is
id: is-01m98sjdcsy837swrxtsmrh5v3
title: Bound multi-root report memory and preserve Python row operations
kind: bug
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m93nj7aynx7fwbb10yjawjf5
hold: null
hold_until: null
review: null
created_at: 2026-12-07T17:42:04.951Z
updated_at: 2026-12-07T22:41:33.839Z
started_at: 2026-12-07T17:45:16.044Z
closed_at: 2026-12-07T22:41:33.839Z
close_reason: "Stabilized in draft PR #484 (head e42c74a80, independent Review B APPROVE #issuecomment-7493757117 and round 2 #issuecomment-7494016348); added __post_init__ normalization, _FrozenMeasureMap.__new__ guard, Rust multi-root/Arc::ptr_eq and Python protocol/pickle-0..5 tests, CHANGELOG #[non_exhaustive] note, and SIM300 lint fix; 21/21 non-RustSec CI green on #484 and 27/27 green on #487."
resolution: null
duplicate_of: null
---
Apply the shared tree cap before expanding discarded roots, avoid retaining all roots’ member vectors, allocate estimates and type mix only on request, and retain measured-row hashing, dataclass conversion, and pickling. Document existing Rust and schema changes.
