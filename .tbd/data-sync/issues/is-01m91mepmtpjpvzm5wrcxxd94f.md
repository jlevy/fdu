---
type: is
id: is-01m91mepmtpjpvzm5wrcxxd94f
title: Qualify reserved JavaScript identifiers in class static blocks
kind: task
status: closed
priority: 2
version: 7
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m91kqs8fbddsb8rb9rardaak
child_order_hints:
  - is-01m91scsd9dk1hq8mcyp5emzyg
hold: null
hold_until: null
review: null
created_at: 2026-12-04T22:57:59.448Z
updated_at: 2026-12-05T00:28:35.084Z
started_at: 2026-12-04T23:04:16.547Z
closed_at: 2026-12-05T00:28:35.083Z
close_reason: "Draft #384 at 25b3f1b7 passes all 23 hosted checks and two Astra reviews. Verified native archive 15904212377 includes 320 arrows/946 originals and 453 class and 10,806 function expressions/945 originals. fdu-9g0g tracks the separate module redeclaration gap."
resolution: null
duplicate_of: null
---
Astra review of #380 confirmed Node and Oxc refuse class C{static{let await;}} in module and script grammar, while the inherited TypeScript reference accepts it. The comparator preserves this disagreement. Qualify binding and reference forms in static blocks against Node and pinned native, including computed keys, nested functions, property names and explicit dialect controls, before advertising any broader JavaScript admission parity.

## Notes

Read-only Node 24.18 and preserved Oxc 0.159 syntax differential ran 56 synthetic controls across module and CommonJS. TypeScript oracle differs from Node on 30 samples, Oxc 0.95 on 8, and the native parser-only projection on 6 (class-static yield and nested module-grammar await). Preserve valid property names and nested CommonJS functions. Use static-block-reserved-identifiers-preflight.json for exact rows. Specify which early errors belong to this optional projection before making a new admission claim.

Independent preflight: Oxc 0.95 with showSemanticErrors matches Node v24.18.0 on all 56 original reserved-identifier controls and 128 expanded controls. Admission of all 538 frozen Metabrowser originals (15,260,935 bytes) is unchanged. Source verification pins oxc_semantic 0.159.0 (crates.io archive SHA256 c61b34d4fb57e1f91ed099708e09b7450960d34d3a706ee84be55f821da27021, upstream d9483516f84068f867e0a3949ac0ec53ef82aa63). Try SemanticBuilder::new_compiler() and its diagnostics in the three private projection paths only after resolving and auditing a pinned lock. Native semantic execution and cost are unmeasured. Keep independent Node admission for plain JS, TypeScript as a separate extraction witness, and qualify JSX independently. Record parse-only and parse-plus-admission costs separately.

Draft #384 at 25b3f1b7 adds exactly pinned Oxc 0.159.0 semantic admission to three test/probe paths. Local make supply-chain verified all pins including oxc_semantic and self_cell. The applied pinned Node test command passed all 23 suites, including 56 original and 128 expanded plain controls and six JSX controls. Independently verified all 946 originals and 18,287,544 bytes are still admitted with exact maps of 320 arrows, 453 classes and 10,806 function expressions. Native candidate run 47452398437 and CI 47452398453 remain open. Preserve parser-only and default entity seams. Measure actual opted-in semantics separately before accepting a public performance target.
