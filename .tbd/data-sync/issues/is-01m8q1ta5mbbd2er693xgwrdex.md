---
type: is
id: is-01m8q1ta5mbbd2er693xgwrdex
title: "Pinned reads phase 2: serving orders join the pin"
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-pinned-reads.md
delegate: claude-code@vm
labels:
  - concurrency
dependencies: []
parent_id: is-01m8q1t083167h6gfxpj45rm8b
hold: null
hold_until: null
created_at: 2026-11-30T20:19:52.628Z
updated_at: 2026-12-01T02:02:31.288Z
started_at: 2026-12-01T02:02:31.288Z
---
Give the serving orders (portable_entries, portable_children, and whatever the memory layer keeps of recent and semantic tallies) chunked sorted storage with the same copy-on-write rule, so Flat, Aggregate, Tree and Continue run on the pin and the guard only publishes versions and takes pins. Sequence after the memory layer that makes PortablePath a shared string, which reshapes the same maps.
