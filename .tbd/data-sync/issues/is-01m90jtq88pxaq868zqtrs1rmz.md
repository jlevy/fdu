---
type: is
id: is-01m90jtq88pxaq868zqtrs1rmz
title: Qualify written TypeScript constructor parameter properties
kind: task
status: in_progress
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex-js-ts
labels:
  - structure
dependencies: []
parent_id: is-01m9041npr2dnnm5zcq82rsccb
hold: null
hold_until: null
created_at: 2026-12-04T13:10:21.703Z
updated_at: 2026-12-04T13:20:23.022Z
started_at: 2026-12-04T13:10:27.505Z
---
Compare the original binding identifier, class owner, written accessibility, readonly, override and optional flags, and original type and initializer spans in immediate implementation constructors of named class declarations. Require independent Oxc and TypeScript agreement on hand-labelled controls and pinned full TS and TSX source files.

## Notes

Local commit 97ace5b4 qualifies named-class implementation constructor parameter properties. The Oxc 0.159.0 probe and TypeScript 5.9.3 oracle matched all 34 authored properties in the 391-file tbd corpus and all three in the originally pinned VS Code source. The existing five-cohort dialect replay passed locally. Seven positive TSX facts, twelve refusal cases, Rustfmt and Clippy, fourteen Rust tests, eight Node harness tests, and the atomic-write check passed. The hosted gate now requires the exact three VS Code properties. Awaiting stack review and hosted execution.
