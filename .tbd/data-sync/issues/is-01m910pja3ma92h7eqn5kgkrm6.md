---
type: is
id: is-01m910pja3ma92h7eqn5kgkrm6
title: "PR #354 A1: preserve nested conditional infer ownership"
kind: bug
status: closed
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m90zfqz5z9fqck8ghz3a3jj6
hold: null
hold_until: null
review: null
created_at: 2026-12-04T17:12:45.634Z
updated_at: 2026-12-04T17:20:28.643Z
started_at: 2026-12-04T17:13:38.518Z
closed_at: 2026-12-04T17:20:28.642Z
close_reason: A1 corrected with failing-before regression, full pertinent controls, hosted rehearsal and byte-identical five-cohort evidence.
resolution: null
duplicate_of: null
---
Independent review A1 at bea8da07e44bcb511b32a7fe79b36c3706cbf133 found that inferredNames wrongly skips an entire nested conditional inside an outer extends operand. TypeScript assigns infer declarations in the nested check/true/false operands to the surrounding extends container; only the nested extends operand is separately owned. Correct the independent Oxc traversal, pin all three counterexamples and retain the existing nested-extends negative. Update the runbook scope explanation; replay all five pinned cohorts after the timing hold. Review supplied in coordinator chat.

## Notes

A1 fixed in 89e8b5e34a1ff0ed696fab88bd1ffe1e529ab211, based on assigned #354 head bea8da07e44bcb511b32a7fe79b36c3706cbf133. The independent Oxc traversal now descends through nested conditional check/true/false operands while omitting only nested extends operands. The pinned TypeScript 5.9.3 getInferTypeContainer implementation confirms nearest-extends ownership. All three supplied counterexamples are retained as labelled fixtures; the existing nested-extends negative remains. The first counterexample fails before the fix, and the full scope group passes afterward. QA runbook wording is corrected. All 18 pertinent TypeScript controls, the full hosted dialect script rehearsal, pinned docs-format-check, syntax and diff checks pass. Five exact original cohort receipts are byte-identical to the prior evidence: 403 originals, 1618 roots, 39 alias-parameter identities, zero disagreements, with the separate zero witness retained. Evidence: typescript-alias-parameters/nested-inference-fix/summary.json, five receipts and hosted-rehearsal.log in the session evidence directory. Clean local commit only; no push, builds or dependency installation. Coordinator owns independent reconfirmation and CI.
