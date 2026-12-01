---
type: is
id: is-01m8q1x05h5at95aazkjq8x5rv
title: One shared string per name and per path in the opened index
kind: task
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
delegate: claude-code@vm
labels:
  - performance
  - memory
dependencies:
  - type: blocks
    target: is-01m8q1ta5mbbd2er693xgwrdex
parent_id: is-01m8pvv98qtse81qex61mre9b8
hold: null
hold_until: null
created_at: 2026-11-30T20:21:20.688Z
updated_at: 2026-12-01T02:03:29.084Z
started_at: 2026-12-01T02:03:20.558Z
---
Plan A item 5 (A4). PortablePath holds Arc<str>; one name allocation is shared by the entry, its parent's child map, and portable_children when the portable spelling equals the native one; a surviving recency key shares the path. Names are stored three times and paths twice today (486 of 733 B/entry); estimated saving 110-160 B/entry. Pinned-reads L2 depends on the shared PortablePath. Verified by the live-heap probe, reference model, and path independence.
