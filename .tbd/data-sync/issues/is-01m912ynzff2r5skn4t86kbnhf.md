---
type: is
id: is-01m912ynzff2r5skn4t86kbnhf
title: Qualify authored JavaScript class extends and local class anchors
kind: task
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex-js-ts
labels:
  - structure
dependencies: []
parent_id: is-01m9041n8ytqq3g1z21sbckgn6
hold: null
hold_until: null
created_at: 2026-12-04T17:52:08.686Z
updated_at: 2026-12-04T18:04:34.546Z
started_at: 2026-12-04T17:52:19.320Z
---
Compare independent TypeScript and Oxc records of JavaScript and JSX class heritage, original source ranges and qualified lexical targets at an explicit finite same-file boundary. Keep TDZ, nested owners, dynamic expressions, external names and runtime target values visible. Replay pinned original cohorts and held-out controls without executing sources.

## Notes

Local authored commit 161b0e54643049665dc1b0e1e3f707171149ea22, exact tested merge head 722fc5e24ad7cefcff8a16708201e11bfd893aa7 atop Python #361 0154e032bc3a2ff8a2937392778a7ae09f4b91bf. Node 24.18.0, TypeScript 5.9.3 and Oxc 0.95.0 agree on all 407 original inputs, 199 written class extends and 9 eligible lexical links. ESLint 392/30/6, Node 3/15/0, Preact JSX 12/154/3. Six adversarial test groups passed before and after the merge. Checked-in hosted ESLint and Node steps and full native dialect runner passed locally with byte-identical receipts. Same immediate source or explicit block statement list only. Runtime superclass values, ancestor scopes, switch case lookup, aliases and cross-file link targets require separate proof. Independent review and hosted CI remain open.
