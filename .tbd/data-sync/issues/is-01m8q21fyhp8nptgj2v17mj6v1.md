---
type: is
id: is-01m8q21fyhp8nptgj2v17mj6v1
title: The tree lists the leaf kinds a selection names
kind: task
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T20:23:47.920Z
updated_at: 2026-12-01T02:03:03.427Z
started_at: 2026-12-01T02:02:31.253Z
---
Plan B U3. Strict fix: kinds=[Symlink] lists symlink leaves instead of nothing, and [File, Symlink] lists both; with no kinds named the tree lists files as today. With U8 every node carries leaf counts. Versioned change, decided 2026-12-01 as Q11: the tree view lists a symlink as a leaf entry by default, with its own size, never its target's, under a report-schema bump, with --kind file,dir restoring today's listing. Nothing follows a symlink out of the scanned tree: following stays governed by the scope's existing follow_symlinks setting (which this build refuses to turn on, ScanConfig::unsupported_axis) and never reaches past the root. Goldens include a link whose target lies outside the root, listed as a leaf with its own size.
