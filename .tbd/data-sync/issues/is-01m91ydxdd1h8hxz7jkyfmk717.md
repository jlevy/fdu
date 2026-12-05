---
type: is
id: is-01m91ydxdd1h8hxz7jkyfmk717
title: Decide TypeScript admission where independent parsers disagree
kind: task
status: in_progress
priority: 2
version: 12
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels:
  - structure
dependencies: []
parent_id: is-01m91x82yak142kvm2qxvrecee
child_order_hints:
  - is-01m925d1eth41t2df5y7xdyf1g
  - is-01m92b4zn5v52jj67etca5e77t
  - is-01m92b5x04qcfa9hhef5a0v2x6
  - is-01m92dby4v4c5appcdfh3z6vtk
hold: null
hold_until: null
created_at: 2026-12-05T01:52:19.372Z
updated_at: 2026-12-05T06:13:23.226Z
started_at: 2026-12-05T01:54:43.412Z
---
FDU’s native Oxc 0.159 accepts minimized for-of let and for-in var definite-assignment binding declarations that TypeScript 5.9.3 rejects with syntactic diagnostics. Older npm Oxc 0.95 also rejects class rest parameter decorators accepted natively, in a separate version-drift lane fdu-fxsj. Preserve complete records and refusals per parser. Establish the advertised TypeScript grammar and document which oracle validates admission before claiming exactness for disputed constructs. Keep checker-only findings separate. Confirm with independent primary-tool evidence.

## Notes

#402 exact 7c852866 adds independent SWC result for the exact held-out syntax inputs. #403 adds version-matched npm Oxc alongside that and independent TypeScript. #404 fixes inherited class index rules while preserving 72 raw parser refusals in the expanded matrix as separate, including contextual index names; approved grammar still needs per-parser evidence and an explicit scope decision.

Verified #405 exact head 28272fd1, native run 47470474075 and checksummed archive 15911483034. On 20 targeted syntax admissions, TypeScript 5.9.3 agrees with SWC Next 0.7.0 on 19 and with both aligned/native Oxc 0.159.0 on 10. SWC and the compiler differ on the bare escaped constructor. The compiler and SWC both admit three free-function decorated-rest specimens rejected by both Oxc bindings. The compiler and SWC both refuse two definite loop bindings and four class index-keyword specimens admitted by both Oxc bindings. Astra is reviewing a compiler-defined syntax profile and the full-record candidate replay; the production backend decision remains open.

Draft #408 adds the separately named TypeScript 5.9.3 compiler syntax profile for interface and enum records. The compatibility lane remains reproducible. One shared parse separates raw refusal, unsupported facets and accepted empty records. Pinned local tests passed 96, with two optional native checks left for CI. A 365-case local focused admission matrix on preserved Oxc probes covers loop bindings, constructor spellings, class and type-member index roles across five filenames. Exact cases, diagnostics and probe digest retained in admission-context-controls.json. Use these controls plus original inventories to qualify the complete independent record projection and candidate backend. This does not close raw grammar, original-corpus parity, cross-file identity or performance.

Exact #408 e1fc5e03 passed all required hosted checks. Native archive 15913539073 verified against run 47475870688 and build merge parent. The compiler profile retained complete ordered interface and enum rows for 13 admitted cases, and no members for 7 syntax refusals. #411 c60208f2 registers a 365-context matrix plus independent original-file comparisons on pinned tbd, TSX, compiler and declaration-library cohorts. 108 pinned focused tests passed, with two optional native checks left to CI. The local preserved Oxc replay agrees with the compiler on 209 of these targeted cases and retains 124 extra admissions and 32 extra refusals. The full comparator archive is local-context-compiler-records.json. Current SWC and aligned Oxc replay, original member qualification and production backend selection remain open.

Independently replayed the current compiler profile on all 391 byte-pinned tbd Git blobs and two original TypeScript compiler files. It matched every ordered interface and enum record in the verified #408 native archive. tbd has 2,005 interface records across 143 files with 248 accepted zero-interface files and 391 accepted zero-enum files. The two positive TypeScript sources have 2,977 interfaces, 1,483 enum members and 1,012 initializer ranges. Both receipt paths retain the exact source inventories and native executable digest. This qualifies those two member projections against the archived probe for these cohorts. #411 exact current whole-file step passed, with final contexts/SWC and per-cohort archive verification pending.

Draft #416 480d2e4f adds the separate SWC compiler-profile probe. Exact hosted run 47482316305 passed. Verified archive 15917237703 SHA-256 b27716f0d2e689af0dc261dc469dc033045140c03870b2196aaf6143f21c1eaf, synthetic build e4f93499 and all seven raw receipt bindings. The adapted SWC probe matched all 365 held-out contexts (225 accepted, 140 clean refusals, 570 ordered entities) and 404/404 pinned original inputs across six cohorts (3,520 ordered authored entities and 84 zero-result files). Re-ran TypeScript 5.9.3 on all 365 fixtures, joined every original file identity against #411 and recomputed all six manifest digests. Raw SWC remains 333/365 and the compiler profile for member rows remains separate. Native completion does not cover production backend, wider compiler dialect/held-out scope or controlled timing. Current dedicated review and exact macOS ticker retry pending.
