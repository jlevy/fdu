---
type: is
id: is-01m92aaek2fpsvkem0eh897k12
title: Require replayable issuer evidence before recording a hook-checked native run
kind: task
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
created_at: 2026-12-05T05:20:08.801Z
updated_at: 2026-12-05T05:44:28.156Z
started_at: 2026-12-05T05:20:09.385Z
closed_at: 2026-12-05T05:44:28.156Z
close_reason: Independent follow-ups verified the fixes. Exact head 16c552cc passed all applicable host gates, with explicit skips, and the marked dispositions are posted.
resolution: null
duplicate_of: null
---
Review B2 on FDU #414. A caller-local issuer hook cannot be re-run from a persisted first-class artifact without a verification receipt. Reject explicit hook claims at the persistence boundary and preserve caller-local use of raw replay.
