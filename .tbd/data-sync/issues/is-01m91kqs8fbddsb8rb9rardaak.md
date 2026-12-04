---
type: is
id: is-01m91kqs8fbddsb8rb9rardaak
title: Qualify restricted JavaScript formal parameter and static block syntax
kind: task
status: in_progress
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m9041n8ytqq3g1z21sbckgn6
child_order_hints:
  - is-01m91mepmtpjpvzm5wrcxxd94f
hold: null
hold_until: null
created_at: 2026-12-04T22:45:28.462Z
updated_at: 2026-12-04T22:57:59.448Z
started_at: 2026-12-04T22:45:36.676Z
---
Bring the isolated JavaScript arrow, class-expression and function-expression admission paths into agreement with independent Node syntax checks for await and yield in formal defaults and class static blocks, including await for-of and resource statements when present. Keep nested function bodies and evaluated class keys valid in their own contexts. First confirm parser recovery on both pinned Oxc versions, add bounded AST checks only to the optional private projections, and requalify all frozen original cohorts with unchanged occurrence counts.
