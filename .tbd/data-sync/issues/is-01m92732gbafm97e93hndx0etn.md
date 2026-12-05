---
type: is
id: is-01m92732gbafm97e93hndx0etn
title: "Fix #409 A1 Cargo artifact debug-info validation"
kind: bug
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels:
  - performance
dependencies: []
parent_id: is-01m924nzxf878fbw2rxkm4mm6a
hold: null
hold_until: null
created_at: 2026-12-05T04:23:41.316Z
updated_at: 2026-12-05T04:23:56.845Z
started_at: 2026-12-05T04:23:56.844Z
---
Cargo reports debug level 0–2, null, or one of its two line-only modes. Accept the valid observed values and reject impossible values in both build and verification. Covered at e5ac0a61 by nine unit tests and independently verified in PR #409 Review C.
