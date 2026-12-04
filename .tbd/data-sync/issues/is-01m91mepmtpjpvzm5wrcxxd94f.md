---
type: is
id: is-01m91mepmtpjpvzm5wrcxxd94f
title: Qualify reserved JavaScript identifiers in class static blocks
kind: task
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m91kqs8fbddsb8rb9rardaak
hold: null
hold_until: null
created_at: 2026-12-04T22:57:59.448Z
updated_at: 2026-12-04T23:04:20.730Z
started_at: 2026-12-04T23:04:16.547Z
---
Astra review of #380 confirmed Node and Oxc refuse class C{static{let await;}} in module and script grammar, while the inherited TypeScript reference accepts it. The comparator preserves this disagreement. Qualify binding and reference forms in static blocks against Node and pinned native, including computed keys, nested functions, property names and explicit dialect controls, before advertising any broader JavaScript admission parity.

## Notes

Read-only Node 24.18 and preserved Oxc 0.159 syntax differential ran 56 synthetic controls across module and CommonJS. TypeScript oracle differs from Node on 30 samples, Oxc 0.95 on 8, and the native parser-only projection on 6 (class-static yield and nested module-grammar await). Preserve valid property names and nested CommonJS functions. Use static-block-reserved-identifiers-preflight.json for exact rows. Specify which early errors belong to this optional projection before making a new admission claim.
