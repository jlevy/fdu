---
type: is
id: is-01m90hn9em1bjvn3jb7bpcwp70
title: Qualify computed class member key syntax in JavaScript and TypeScript
kind: task
status: closed
priority: 1
version: 6
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex-js-ts
labels:
  - structure
dependencies: []
parent_id: is-01m9041n8ytqq3g1z21sbckgn6
hold: null
hold_until: null
review: null
created_at: 2026-12-04T12:49:55.154Z
updated_at: 2026-12-04T13:25:55.183Z
started_at: 2026-12-04T12:50:00.911Z
closed_at: 2026-12-04T13:25:55.181Z
close_reason: "Draft #323 at 12b71ec1 passed its exact independent review and full hosted standard and native CI. The native replay requires both original positive computed-key witnesses."
resolution: null
duplicate_of: null
---
Also advances fdu-cmer. Compare explicit computed keys of immediate members of named class declarations. Compare expression byte spans and original spelling, enclosing class identifier byte start, member kind, and written static modifier with independent TypeScript and Oxc frontends on existing fixed originals and hand-labelled cases. Keep this a source syntax facet.

## Notes

Reviewed draft #323 at 12b71ec1 qualifies original computed expressions in immediate members of named JavaScript and TypeScript class declarations. The 949 prior whole-file sources all agree on zero facts for this projection. Two mandatory whole-file witnesses, pinned yocto-queue index.js and VS Code src/vs/base/common/history.ts, independently require nonzero facts and each match one computed Symbol.iterator method. Ten hand-labelled TSX occurrences and 25 independent boundary controls pass. The retained summary preserves the older local staging digest and records the actual upstream-path witness manifest. Hosted exact gated replay is running. Class expressions, runtime key values and resolved targets have separate scope.
