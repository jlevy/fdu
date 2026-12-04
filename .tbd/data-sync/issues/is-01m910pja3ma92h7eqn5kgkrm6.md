---
type: is
id: is-01m910pja3ma92h7eqn5kgkrm6
title: "PR #354 A1: preserve nested conditional infer ownership"
kind: bug
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m90zfqz5z9fqck8ghz3a3jj6
hold: null
hold_until: null
created_at: 2026-12-04T17:12:45.634Z
updated_at: 2026-12-04T17:13:38.519Z
started_at: 2026-12-04T17:13:38.518Z
---
Independent review A1 at bea8da07e44bcb511b32a7fe79b36c3706cbf133 found that inferredNames wrongly skips an entire nested conditional inside an outer extends operand. TypeScript assigns infer declarations in the nested check/true/false operands to the surrounding extends container; only the nested extends operand is separately owned. Correct the independent Oxc traversal, pin all three counterexamples and retain the existing nested-extends negative. Update the runbook scope explanation; replay all five pinned cohorts after the timing hold. Review supplied in coordinator chat.
