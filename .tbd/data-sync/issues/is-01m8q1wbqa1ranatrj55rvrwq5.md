---
type: is
id: is-01m8q1wbqa1ranatrj55rvrwq5
title: One opened read shares one selection walk among its report projections
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
delegate: claude-code@vm
labels:
  - performance
dependencies: []
parent_id: is-01m8pvv98qtse81qex61mre9b8
hold: null
hold_until: null
created_at: 2026-11-30T20:20:59.754Z
updated_at: 2026-11-30T23:08:56.908Z
started_at: 2026-11-30T23:08:56.908Z
---
Plan A item 2 (U11, general form). When one read carries several report projections that each need a selection walk, traverse once and test each selection per entry. No API change. Verified against separate walks per projection, with identical reports and work counted as performed.
