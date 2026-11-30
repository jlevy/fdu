---
type: is
id: is-01m8q2mjtcc4antkp3ztsksjjj
title: Store each retained name and portable path once
kind: task
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-08-31-fdu-streaming-performance-parity.md
delegate: claude-code@vm
labels:
  - performance
  - memory
dependencies: []
parent_id: is-01kzwk20wzb7qcahfa3hq6mn4f
hold: null
hold_until: null
created_at: 2026-11-30T20:34:13.452Z
updated_at: 2026-11-30T20:34:21.836Z
started_at: 2026-11-30T20:34:21.836Z
---
H20 and A4: an opened root stores each name three times (Entry.name, the mutable child map, PortableChildren) and each portable path twice (portable_entries, recent_files). Share the allocations (PortablePath over Arc<str>, child-map keys that borrow the shared path or name) keeping public shapes. Measure B/entry at 50k and 300k with identical outputs.
