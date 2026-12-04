---
type: is
id: is-01m91kqs8fbddsb8rb9rardaak
title: Qualify restricted JavaScript formal parameter and static block syntax
kind: task
status: closed
priority: 1
version: 6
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
review: null
created_at: 2026-12-04T22:45:28.462Z
updated_at: 2026-12-04T23:17:38.579Z
started_at: 2026-12-04T22:45:36.676Z
closed_at: 2026-12-04T23:17:38.578Z
close_reason: "Draft #380 exact head f526454a passed all 23 hosted checks and both independent senior reviews. Verified native artifact 15899831273 from run 47442040739 attempt 2; all 13 pinned original-corpus receipts are exact. The adjacent reserved identifier scope is tracked in fdu-dyn3."
resolution: null
duplicate_of: null
---
Bring the isolated JavaScript arrow, class-expression and function-expression admission paths into agreement with independent Node syntax checks for await and yield in formal defaults and class static blocks, including await for-of and resource statements when present. Keep nested function bodies and evaluated class keys valid in their own contexts. First confirm parser recovery on both pinned Oxc versions, add bounded AST checks only to the optional private projections, and requalify all frozen original cohorts with unchanged occurrence counts.

## Notes

Draft #380 (f526454a) adds a private native admission pass and the independent Oxc context check for formal parameters and class static blocks. Twenty focused groups passed. The 538 Meta originals retained 318 arrow bindings, 438 class expressions and 10,713 function expressions. Astra A found no introduced defect in 308 additional cross-product controls and identified an inherited reserved identifier case tracked in fdu-dyn3. Exact native CI 47442040739 pending.

Both Astra reviews are posted and found no introduced issue. General CI at f526454a passed. Native workflow 47442040739 was cancelled during its first supply-chain job; rerun on unchanged head remains active.
