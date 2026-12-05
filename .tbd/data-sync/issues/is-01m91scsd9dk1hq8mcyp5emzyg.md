---
type: is
id: is-01m91scsd9dk1hq8mcyp5emzyg
title: Qualify JavaScript module import binding redeclarations
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m91mepmtpjpvzm5wrcxxd94f
hold: null
hold_until: null
created_at: 2026-12-05T00:24:19.624Z
updated_at: 2026-12-05T00:36:44.675Z
started_at: 2026-12-05T00:36:44.675Z
---
Astra Review B on #384 checked 184 additional Node/Oxc/TypeScript controls. The Oxc 0.95 reference accepts an import binding and same-name lexical declaration in .mjs, .js and .jsx where Node refuses. Oxc 0.159 native source checks the collision, with execution on a rebuilt native probe still to confirm. Qualify lexical, variable and function collisions and valid aliased or nested controls. Require independently validated admission before claiming this separate whole-source case.
