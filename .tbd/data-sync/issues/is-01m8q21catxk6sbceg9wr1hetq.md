---
type: is
id: is-01m8q21catxk6sbceg9wr1hetq
title: Opened reports take EntrySelection; report rows carry portable_path and classification; nanosecond instants in Python
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T20:23:44.217Z
updated_at: 2026-11-30T23:08:56.902Z
started_at: 2026-11-30T23:08:56.902Z
---
Plan B U1. Core: ReportRequest takes an EntrySelection where it took the query's Selection, so Flat, Aggregate, and reports share one selection type. Inside an opened read, report file rows and tree nodes carry portable_path, and file rows carry NameClassification when RowShape asks. Python: ReportProjection takes EntrySelection; Selection.since/before also accept int nanoseconds. CLI unchanged; one-shot reports keep native names. Verified: report vs Flat+Aggregate agreement, portable_path round trip through Lookup, +/-1 ns window edges from Rust and Python.
