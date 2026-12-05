---
type: is
id: is-01m91yc9heq2mhqaef1ed05vyt
title: Evaluate a version-aligned Oxc reference for syntax admission
kind: task
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels:
  - structure
dependencies: []
parent_id: is-01m91x82yak142kvm2qxvrecee
hold: null
hold_until: null
created_at: 2026-12-05T01:51:26.254Z
updated_at: 2026-12-05T02:59:32.880Z
started_at: 2026-12-05T01:54:43.992Z
---
Native Oxc is pinned at 0.159.0 while npm Oxc rehearsal uses 0.95.0 and has verified inherited overrefusals for decorated class rest parameters and dropped parser fields. Official npm oxc-parser 0.159.0 was published 2026-11-16 UTC and is outside the 14-day cool-off as of 2026-12-05. Old and aligned registry tarball integrity and Node engine constraints verified in memory; no installation or pin change. Compare both pinned bindings on exact current syntax and ordered-record receipts before any upgrade. Preserve TypeScript as the independent parser witness, audit all lock and optional native dependencies, and require exact original corpus behavior across the 31 currently version-bound source references.

## Notes

#403 exact 83cbdfd7 published with isolated npm Oxc 0.159.0 v3 lock, all 21 metadata and tarball SHA512 records and 14-day policy verified. Earlier Node legacy 0.95 lock untouched. Exact supply-chain job 145516631819 passed; hosted actual aligned syntax results pending. #404 extends fixtures with six contextual index-name differences.
