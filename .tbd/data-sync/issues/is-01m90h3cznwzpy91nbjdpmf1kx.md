---
type: is
id: is-01m90h3cznwzpy91nbjdpmf1kx
title: Qualify authored Rust use leaves against independent native syntax
kind: task
status: closed
priority: 1
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m9041p4e7tc34td3rt75bmar
hold: null
hold_until: null
review: null
created_at: 2026-12-04T12:40:08.948Z
updated_at: 2026-12-04T13:25:35.324Z
started_at: 2026-12-04T12:40:42.115Z
closed_at: 2026-12-04T13:25:35.323Z
close_reason: "Draft #324 at 4ac45638 passed independent review, exact 2,713 use leaves across 149 originals and the full hosted checks. Rust target resolution and raw parser refusals remain separate."
resolution: null
duplicate_of: null
---
Exploration-only Syn use-leaf projection compared with pinned rust-analyzer and rustfmt over the identical 149 original files. Cover direct/grouped/nested paths, aliases, self, glob, written visibility and reexports, original token/leaf ranges, duplicate names and whole-file fail-closed controls. Preserve authored occurrences without Cargo target resolution or macro expansion; no production parser dependency or performance claim.

## Notes

Reviewed draft #324 at 4ac45638 matches all 2,713 Rust use leaves across 149 pinned original FDU/eza files, including all eight zero-use files. Native controls verify grouping, original byte ranges, raw names, aliases, visibility and refusal. The independent review reproduced unsupported nested absolute group refusal and the pinned native oracle's BOM admission boundary. Hosted Linux reconstructs the same frozen native facts. Cargo names and unresolved or resolved target edges retain separate product qualification in fdu-qkpq and fdu-qqfp.
