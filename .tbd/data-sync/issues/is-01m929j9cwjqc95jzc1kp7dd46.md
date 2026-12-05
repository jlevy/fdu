---
type: is
id: is-01m929j9cwjqc95jzc1kp7dd46
title: Use eligible ratio pairs for native percentage intervals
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
created_at: 2026-12-05T05:06:57.052Z
updated_at: 2026-12-05T05:44:28.128Z
started_at: 2026-12-05T05:06:57.577Z
closed_at: 2026-12-05T05:44:28.128Z
close_reason: Independent follow-ups verified the fixes. Exact head 16c552cc passed all applicable host gates, with explicit skips, and the marked dispositions are posted.
resolution: null
duplicate_of: null
---
Review A2 on PR #414. Show percentage comparisons only with at least three paired nonzero controls. Preserve valid arm medians and actual eligible denominators.
