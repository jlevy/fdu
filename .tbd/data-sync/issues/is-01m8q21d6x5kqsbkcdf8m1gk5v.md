---
type: is
id: is-01m8q21d6x5kqsbkcdf8m1gk5v
title: Select by registry kind, family, and group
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
created_at: 2026-11-30T20:23:45.116Z
updated_at: 2026-12-01T02:02:31.298Z
started_at: 2026-12-01T02:02:31.298Z
---
Plan B U2. EntrySelection.kind_ids, family_ids, group_ids as one classification filter (union across the three lists; files only), in Rust and Python. Committed on claude/fdu-classification-selection (Flat and Aggregate evaluate it); reports reach it with U1. CLI spelling depends on Plan B open question 1 (one selection type). Verified: summary under kind_ids=[k] equals the types row for k.
