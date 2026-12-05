---
type: is
id: is-01m92aaf9ta3d9frb3q8j55x55
title: Reject impossible quiet-host pressure observations in native comparisons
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
created_at: 2026-12-05T05:20:09.529Z
updated_at: 2026-12-05T05:44:28.161Z
started_at: 2026-12-05T05:20:10.068Z
closed_at: 2026-12-05T05:44:28.161Z
close_reason: Independent follow-ups verified the fixes. Exact head 16c552cc passed all applicable host gates, with explicit skips, and the marked dispositions are posted.
resolution: null
duplicate_of: null
---
Review B3 on FDU #414. Validate sampled numeric CPU occupancy and observed load ranges at the collector and during replay. Keep the pair quarantined when a pressure snapshot is impossible.
