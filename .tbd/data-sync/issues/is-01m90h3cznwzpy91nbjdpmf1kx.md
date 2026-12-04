---
type: is
id: is-01m90h3cznwzpy91nbjdpmf1kx
title: Qualify authored Rust use leaves against independent native syntax
kind: task
status: in_progress
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m9041p4e7tc34td3rt75bmar
hold: null
hold_until: null
created_at: 2026-12-04T12:40:08.948Z
updated_at: 2026-12-04T12:58:14.133Z
started_at: 2026-12-04T12:40:42.115Z
---
Exploration-only Syn use-leaf projection compared with pinned rust-analyzer and rustfmt over the identical 149 original files. Cover direct/grouped/nested paths, aliases, self, glob, written visibility and reexports, original token/leaf ranges, duplicate names and whole-file fail-closed controls. Preserve authored occurrences without Cargo target resolution or macro expansion; no production parser dependency or performance claim.

## Notes

Local implementation commit f374acfd97cc7e4cea62f16722c5aac84a8375f0 on fc1ab6f852187459750c34ad4597ccde36458d51. Independent Syn and pinned rust-analyzer agree on all 2,713 authored use-leaf occurrences over the identical 149 original files / 6,199,727 bytes: FDU 1,994, eza 719; 2,592 named, 109 glob and 12 self leaves; 106 aliases and 380 leaves with explicit written visibility. Eight zero-use files remain in the denominator. Native fact digest 07a3e142d622c67842d56c4c6d682377ddb1b2481c7d70c318c3af844ba95464 is frozen alongside original inventory identity.

Thirteen hand-labelled source controls and three native-syntax corruption controls pass; missing/duplicate/reordered/changed-field and frozen-inventory mutations fail. Three Rust tests, Clippy with warnings denied, release build, Ruff format/lint, atomic-write and module-name checks pass. No new dependencies or production code. Final replay evidence is rust-use-leaf-evidence/corpus-qualified.json. Candidate refuses nested absolute group syntax retained by Syn as Verbatim; follow-up fdu-em6w tracks that qualification gap. Cargo targets, namespaces/resolution, macro expansion, extern crate, attributes/owners, and resource performance remain unqualified. Parent owns independent review, merge-up, hosted wiring, documentation and full merged-layer gate; bead remains open for those.
