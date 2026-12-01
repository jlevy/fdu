---
type: is
id: is-01m8q21fyhp8nptgj2v17mj6v1
title: The tree lists the leaf kinds a selection names
kind: task
status: open
priority: 2
version: 7
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: null
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T20:23:47.920Z
updated_at: 2026-12-01T23:02:36.268Z
started_at: 2026-12-01T02:02:31.253Z
---
Plan B U3. Strict fix: kinds=[Symlink] lists symlink leaves instead of nothing, and [File, Symlink] lists both; with no kinds named the tree lists files as today. With U8 every node carries leaf counts. Versioned change, decided 2026-12-01 as Q11: the tree view lists a symlink as a leaf entry by default, with its own size, never its target's, under a report-schema bump, with --kind file,dir restoring today's listing. Nothing follows a symlink out of the scanned tree: following stays governed by the scope's existing follow_symlinks setting (which this build refuses to turn on, ScanConfig::unsupported_axis) and never reaches past the root. Goldens include a link whose target lies outside the root, listed as a leaf with its own size.

## Notes

2026-12-01, Q24 (decided by the maintainer on review A of jlevy/metabrowser#1003, https://github.com/jlevy/metabrowser/pull/1003#issuecomment-7325462255): U3's strict fix (a selection that names symlinks lists them) moves into Must Land Before an Embedder Integration Is Rebuilt (step 10, beside G16 and U8); the default listing (Q11) can follow. Priority stays P2, which already matches the other open must-land items. Need verified against Metabrowser at f5cc74682: its filters keep symlinks unless an extension, name, family, recency, or size predicate is set (python_inventory.py:2669-2675), so a filter that only hides ignored files keeps them. Q25, the same day: type groups classify files only, a symlink is in no type group, and symlinks are listed and counted on their own (U3, U8); Metabrowser's Python backend, whose Group by puts every symlink in other (python_inventory.py:2585-2586), changes to match. Recorded on jlevy/fdu#223 at 48825b68.
