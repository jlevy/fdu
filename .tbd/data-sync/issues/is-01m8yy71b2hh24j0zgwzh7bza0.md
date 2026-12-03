---
type: is
id: is-01m8yy71b2hh24j0zgwzh7bza0
title: Stream scanner-ready Python names and punctuation
kind: task
status: in_progress
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8yy71s6mk0ptdf61wqky5f5
  - type: blocks
    target: is-01m8yffqk35b52fx94drgjgccw
parent_id: is-01m8yffqk35b52fx94drgjgccw
hold: null
hold_until: null
created_at: 2026-12-03T21:50:50.720Z
updated_at: 2026-12-03T22:12:38.200Z
started_at: 2026-12-03T22:12:38.197Z
---
Produce bounded Python names and punctuation from the shared classifier’s committed code fragments and literal transitions. Keep half-open offsets in the original bytes and distinguish statement code from replacement expressions. Combine ordinary-string prefixes with their following quote only at a verified token boundary. Keep soft keywords as names until the scanner has statement context.

Replay the same normalized facts against the CPython fixtures and under every byte split, including UTF-8 characters and operator spans. Retain a source range when the spelling exceeds the configured bound, and report incomplete identification without treating a truncated spelling as a name. Keep entity recognition in fdu-7osi.
