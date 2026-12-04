---
type: is
id: is-01m90pqgnsygfbb2qk5bk8yw6m
title: Qualify JavaScript ESM relative module targets against Node
kind: task
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex-js-ts
labels: []
dependencies: []
parent_id: is-01m8qmzzmx32305jyrv2spz2m6
hold: null
hold_until: null
created_at: 2026-12-04T14:18:30.968Z
updated_at: 2026-12-04T14:35:53.569Z
started_at: 2026-12-04T14:21:14.329Z
---
Compare an inventory-only resolver with pinned Node ESM relative-file resolution on original JavaScript corpora. Check URL percent encoding, exact extensions, directory refusal and nonexistent files without importing modules. Account for CJS, JSX/build-tool policies, package exports and unsupported spellings separately. Require exact source inventories and positive witnesses in realistic repositories.

## Notes

Local commit a9a00d11 above e05dc33f qualifies inventory-only JavaScript relative ESM targets against pinned Node v24.18.0 import.meta.resolve with explicit real parent paths and empty file-only mirrors. Oxc and TypeScript written projections agreed on all 1,284 occurrences across the pinned 538 Metabrowser and two yocto-queue files. Node agreed on 1,139 and one relative targets respectively, and fresh repeats were byte-identical. Hand-labelled controls cover exact extensions, encoded names and dot segments, invalid encodings, directory refusals, missing files, case, symlink omission, and explicit format/query/fragment exclusions. No project modules were loaded. Awaiting integration, independent review, and hosted runs.
