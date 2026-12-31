---
type: is
id: is-01m8q21fyhp8nptgj2v17mj6v1
title: The tree lists the leaf kinds a selection names
kind: task
status: in_progress
priority: 2
version: 12
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: antigravity-7b791e1d@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01mb4m7t5z1a3q1vs3157h3z17
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T20:23:47.920Z
updated_at: 2026-12-31T04:50:15.226Z
started_at: 2026-12-01T02:02:31.253Z
---
Plan B U3. Strict fix: kinds=[Symlink] lists symlink leaves instead of nothing, and [File, Symlink] lists both; with no kinds named the tree lists files as today. With U8 every node carries leaf counts. Versioned change, decided 2026-12-01 as Q11: the tree view lists a symlink as a leaf entry by default, with its own size, never its target's, under a report-schema bump, with --kind file,dir restoring today's listing. Nothing follows a symlink out of the scanned tree: following stays governed by the scope's existing follow_symlinks setting (which this build refuses to turn on, ScanConfig::unsupported_axis) and never reaches past the root. Goldens include a link whose target lies outside the root, listed as a leaf with its own size.

## Notes

Implemented on Layer 2 branch feat/roadmap-2-unified-filter (PR #522, commit 16138c0a2, GitHub Stack #521). Local make check and make cross-lint passed; awaiting CI 21/21 and PR merge before closing.
