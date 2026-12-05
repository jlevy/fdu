---
type: is
id: is-01m92d4xxs3a0pcrzz5f5j0qdq
title: Bound verified source reads during concurrent growth
kind: bug
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m92b5wm1amhnh7vq3n33vfaw
hold: null
hold_until: null
created_at: 2026-12-05T06:09:33.625Z
updated_at: 2026-12-05T06:10:25.109Z
started_at: 2026-12-05T06:10:25.108Z
---
Track PR #423 Astra review A1. Bound explicit capture to the verified size plus one EOF probe and refuse a growing source immediately. Preserve the ordinary analysis path and demonstrate the bound with a controlled reader.
