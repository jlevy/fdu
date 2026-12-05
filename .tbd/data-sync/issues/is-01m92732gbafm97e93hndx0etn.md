---
type: is
id: is-01m92732gbafm97e93hndx0etn
title: "Fix #409 A1 Cargo artifact debug-info validation"
kind: bug
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels:
  - performance
dependencies: []
parent_id: is-01m924nzxf878fbw2rxkm4mm6a
hold: null
hold_until: null
review: null
created_at: 2026-12-05T04:23:41.316Z
updated_at: 2026-12-05T04:24:53.629Z
started_at: 2026-12-05T04:23:56.844Z
closed_at: 2026-12-05T04:24:53.628Z
close_reason: "Fixed and independently verified at e5ac0a61; required build-provenance CI remains tracked on #409."
resolution: null
duplicate_of: null
---
Cargo reports debug level 0–2, null, or one of its two line-only modes. Accept the valid observed values and reject impossible values in both build and verification. Covered at e5ac0a61 by nine unit tests and independently verified in PR #409 Review C.
