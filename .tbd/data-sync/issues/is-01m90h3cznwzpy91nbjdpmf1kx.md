---
type: is
id: is-01m90h3cznwzpy91nbjdpmf1kx
title: Qualify authored Rust use leaves against independent native syntax
kind: task
status: open
priority: 1
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies: []
parent_id: is-01m9041p4e7tc34td3rt75bmar
created_at: 2026-12-04T12:40:08.948Z
updated_at: 2026-12-04T12:40:08.948Z
---
Exploration-only Syn use-leaf projection compared with pinned rust-analyzer and rustfmt over the identical 149 original files. Cover direct/grouped/nested paths, aliases, self, glob, written visibility and reexports, original token/leaf ranges, duplicate names and whole-file fail-closed controls. Preserve authored occurrences without Cargo target resolution or macro expansion; no production parser dependency or performance claim.
