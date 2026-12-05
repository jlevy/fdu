---
type: is
id: is-01m91scsd9dk1hq8mcyp5emzyg
title: Qualify JavaScript module import binding redeclarations
kind: task
status: in_progress
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m91mepmtpjpvzm5wrcxxd94f
hold: null
hold_until: null
created_at: 2026-12-05T00:24:19.624Z
updated_at: 2026-12-05T00:50:02.236Z
started_at: 2026-12-05T00:36:44.675Z
---
Astra Review B on #384 checked 184 additional Node/Oxc/TypeScript controls. The Oxc 0.95 reference accepts an import binding and same-name lexical declaration in .mjs, .js and .jsx where Node refuses. Oxc 0.159 native source checks the collision, with execution on a rebuilt native probe still to confirm. Qualify lexical, variable and function collisions and valid aliased or nested controls. Require independently validated admission before claiming this separate whole-source case.

## Notes

Independent exact preflight matched Node 24.18 on all 2,814 original synthetic plain JS contexts (812 accepted, 2,002 refused) and eight labelled JSX cases, covering static import local names versus lexical and direct/hoisted module bindings. Node source admission and TypeScript extraction remain independently checked. Across the five pinned cohorts all 946 originals and 18,287,544 bytes qualified unchanged with both proposed guards. Evidence fdu-9g0g-admission-preflight.mjs (SHA 90e74da38108a383773732e8f6e522215f0b910f50aadfd01e16930e7c8f417f) and JSON (SHA 938309e5c78b7d1687fd536556e4beacc2b9a5d9e64ce49f3c9d112762aaa82b) retained in the JS evidence folder. Agent implementing focused reference correction in reused source checkout; require exact native fixture replay before claiming closure.

Draft #387 at dd348ba5 carries the independent import-binding fix and checked-in controls. Local 26 reference test suites, full 2,814 original synthetic Node controls and all 946 pinned original source files pass, retaining 320 arrows, 453 class expressions and 10,806 function expressions. Astra A additionally found a TypeScript binder false-negative for declarations initialized by require and access expressions. Fix underway with an independent TypeScript AST binding-scope check and focused additional fixtures. Keep exact qualification pending the fix and hosted native on the final head.
