---
type: is
id: is-01m91rnsjxr31dab6g6wgwpejt
title: Qualify TypeScript namespace export declaration restrictions
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m91mtb4m6y494pvj63et68n9
hold: null
hold_until: null
created_at: 2026-12-05T00:11:46.140Z
updated_at: 2026-12-05T00:39:25.803Z
started_at: 2026-12-05T00:39:25.801Z
---
Exact pinned preflight found 45 TS1063 export assignments and 45 TS1316 export-as-namespace declarations in named namespace contexts accepted by at least one reference but refused by Oxc 0.159. Validate each reference independently and reproduce native admission, including quoted/global blocks, nested scopes, declaration filenames, and legitimate top-level forms. Preserve exact frozen member denominators.
