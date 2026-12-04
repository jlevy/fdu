---
type: is
id: is-01m90hn9em1bjvn3jb7bpcwp70
title: Qualify computed class member key syntax in JavaScript and TypeScript
kind: task
status: in_progress
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex-js-ts
labels:
  - structure
dependencies: []
parent_id: is-01m9041n8ytqq3g1z21sbckgn6
hold: null
hold_until: null
created_at: 2026-12-04T12:49:55.154Z
updated_at: 2026-12-04T13:01:17.266Z
started_at: 2026-12-04T12:50:00.911Z
---
Also advances fdu-cmer. Compare explicit computed keys of immediate members of named class declarations. Compare expression byte spans and original spelling, enclosing class identifier byte start, member kind, and written static modifier with independent TypeScript and Oxc frontends on existing fixed originals and hand-labelled cases. Keep this a source syntax facet.

## Notes

Local commits 64eb266d and 0819dfd3 qualify original expression spelling and UTF-8 byte span, kind, static flag, and named class owner identifier start. All 949 original pinned files passed with zero computed keys. Ten hand-labelled TSX facts and two newly registered positive whole-file witnesses passed. The existing hosted dialect command passed locally on all five cohorts. yocto-queue JavaScript and VS Code TypeScript each matched the required independently sourced fact exactly. Rust tests, Rustfmt, Clippy, dual-oracle Node controls, manifest tests, and ordered comparison tests passed. Awaiting stack publication and independent review.
