---
type: is
id: is-01m90vxryxvns8r0f5er1fyvre
title: Qualify inventory-only relative CommonJS require targets
kind: task
status: closed
priority: 2
version: 6
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex-js-ts
labels:
  - structure
dependencies: []
parent_id: is-01m90swrghnyrs209f95c4hhtn
hold: null
hold_until: null
review: null
created_at: 2026-12-04T15:49:18.940Z
updated_at: 2026-12-04T16:37:15.091Z
started_at: 2026-12-04T15:49:30.764Z
closed_at: 2026-12-04T16:37:15.090Z
close_reason: null
resolution: null
duplicate_of: null
---
Replay the pinned ESLint written CommonJS occurrence receipt through an inventory-only relative path resolver and Node 24.18.0 createRequire.resolve against staged inert files. Qualify exact and extension/directory file lookup with explicit escape, configuration, and nonportable outcomes. Keep runtime loader binding, package and bare lookup separate.

## Notes

Local proof 75cef895. Exact original ESLint lib archive verified against 398 Git blobs, including all 392 files in the written and lexical-binding receipts. Node 24.18.0 agreed on all 664 eligible paths. Totals are 633 extension, 20 directory index and 11 exact. Of the other 155 written occurrences, 39 are builtins, 99 bare requests, 14 leave the source inventory and 3 use an expression. Four control groups passed. Runtime loader identity, package resolution, independent review and hosted CI remain separate.

Draft FDU #346, head d9b154e14a53acd983cf916e32f6ab13ed8a7c23, agrees with Node 24.18.0 on all 664 eligible finite file targets and accounts for all 819 written calls across 392 original source files. Independent review caught mutually forged receipts; original-byte TypeScript replay and adversarial controls now reject them. Astra follow-up cleared findings on the final head. Await exact-head hosted checks.

All 23 hosted checks passed on exact final head d9b154e14a53acd983cf916e32f6ab13ed8a7c23. Two checks were intentionally skipped. Independent review A1 and its exact-head follow-up are recorded on draft #346. Scope covers source-verified finite paths only.
