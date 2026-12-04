---
type: is
id: is-01m91mepmtpjpvzm5wrcxxd94f
title: Qualify reserved JavaScript identifiers in class static blocks
kind: task
status: in_progress
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m91kqs8fbddsb8rb9rardaak
hold: null
hold_until: null
created_at: 2026-12-04T22:57:59.448Z
updated_at: 2026-12-04T23:54:19.956Z
started_at: 2026-12-04T23:04:16.547Z
---
Astra review of #380 confirmed Node and Oxc refuse class C{static{let await;}} in module and script grammar, while the inherited TypeScript reference accepts it. The comparator preserves this disagreement. Qualify binding and reference forms in static blocks against Node and pinned native, including computed keys, nested functions, property names and explicit dialect controls, before advertising any broader JavaScript admission parity.

## Notes

Read-only Node 24.18 and preserved Oxc 0.159 syntax differential ran 56 synthetic controls across module and CommonJS. TypeScript oracle differs from Node on 30 samples, Oxc 0.95 on 8, and the native parser-only projection on 6 (class-static yield and nested module-grammar await). Preserve valid property names and nested CommonJS functions. Use static-block-reserved-identifiers-preflight.json for exact rows. Specify which early errors belong to this optional projection before making a new admission claim.

Independent preflight: Oxc 0.95 with showSemanticErrors matches Node v24.18.0 on all 56 original reserved-identifier controls and 128 expanded controls. Admission of all 538 frozen Metabrowser originals (15,260,935 bytes) is unchanged. Source verification pins oxc_semantic 0.159.0 (crates.io archive SHA256 c61b34d4fb57e1f91ed099708e09b7450960d34d3a706ee84be55f821da27021, upstream d9483516f84068f867e0a3949ac0ec53ef82aa63). Try SemanticBuilder::new_compiler() and its diagnostics in the three private projection paths only after resolving and auditing a pinned lock. Native semantic execution and cost are unmeasured. Keep independent Node admission for plain JS, TypeScript as a separate extraction witness, and qualify JSX independently. Record parse-only and parse-plus-admission costs separately.
