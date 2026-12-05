---
type: is
id: is-01m92aadv64f3z0c2n69cfbcqh
title: Bind serialized native endpoints to enclosing child wall time
kind: task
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
created_at: 2026-12-05T05:20:08.037Z
updated_at: 2026-12-05T05:20:08.598Z
started_at: 2026-12-05T05:20:08.597Z
---
Review B1 on FDU #414. Reject comparisons when the sum of serial through-drop endpoints exceeds the whole-child interval. Quarantine both arms while retaining diagnostics, and recompute that decision during archive replay.
