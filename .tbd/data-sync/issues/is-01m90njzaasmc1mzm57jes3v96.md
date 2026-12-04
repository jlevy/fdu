---
type: is
id: is-01m90njzaasmc1mzm57jes3v96
title: Qualify TypeScript relative module targets against the compiler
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
created_at: 2026-12-04T13:58:33.544Z
updated_at: 2026-12-04T14:08:13.707Z
started_at: 2026-12-04T13:59:59.590Z
---
Compare the target decisions of a static path inventory candidate against the pinned TypeScript resolver without executing project code. Start with relative import/export specifiers, explicit Node or bundler mode and exact extension substitution, package index and unresolved cases. Preserve the original pinned source denominators and grade project configuration, workspace aliases and packages in separate evidence.

## Notes

Local commit 64606a68 based on c642df26 qualifies an inventory-only relative path candidate against TypeScript 5.9.3 Bundler resolution. Oxc and TypeScript written syntax matched on all 397 original TS/TSX files. All 1,486 tbd relative occurrences and all three Radix TSX relative occurrences resolved identically. The tbd denominator includes 1,439 static imports, 33 literal dynamic imports, 14 re-exports, and 222 statement type-only occurrences. Hand-labelled controls cover extension substitutions, directory indexes, file precedence and shadowed alternatives, missing files, case, and scope boundaries. Package and config inputs, aliases, symlinks, nonrelative requests, escaping paths, and runtime semantics are outside this slice. Awaiting integration, independent review, and hosted runs.
