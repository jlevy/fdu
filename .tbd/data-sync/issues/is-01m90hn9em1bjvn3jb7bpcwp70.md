---
type: is
id: is-01m90hn9em1bjvn3jb7bpcwp70
title: Qualify computed class member key syntax in JavaScript and TypeScript
kind: task
status: in_progress
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex-js-ts
labels:
  - structure
dependencies: []
parent_id: is-01m9041n8ytqq3g1z21sbckgn6
hold: null
hold_until: null
created_at: 2026-12-04T12:49:55.154Z
updated_at: 2026-12-04T12:58:04.515Z
started_at: 2026-12-04T12:50:00.911Z
---
Also advances fdu-cmer. Compare explicit computed keys of immediate members of named class declarations. Compare expression byte spans and original spelling, enclosing class identifier byte start, member kind, and written static modifier with independent TypeScript and Oxc frontends on existing fixed originals and hand-labelled cases. Keep this a source syntax facet.

## Notes

Local commit 64eb266d qualifies original computed key expression spelling, half-open UTF-8 spans, kind, static flag, and class owner identifier start. All 949 original pinned whole files passed with zero computed keys. Ten hand-labelled TSX occurrences and one each in original whole JavaScript and TypeScript files from yocto-queue and VS Code matched exactly. Rust tests, Rustfmt, Clippy, dual-oracle Node controls, and the dialect manifest tests passed. Awaiting stack publication and independent review.
