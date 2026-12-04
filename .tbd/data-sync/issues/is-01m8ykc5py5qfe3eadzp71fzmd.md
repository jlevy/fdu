---
type: is
id: is-01m8ykc5py5qfe3eadzp71fzmd
title: Qualify scanner performance against code-only and native frontend baselines
kind: task
status: in_progress
priority: 2
version: 6
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m9041rg2sx73ekzwac6fx577
parent_id: is-01m8q1w3b40gpyej8z0r9htgzd
child_order_hints:
  - is-01m8z2v6e25rznw0cfyvqk9naf
hold: null
hold_until: null
created_at: 2026-12-03T18:41:24.701Z
updated_at: 2026-12-04T21:23:16.985Z
started_at: 2026-12-04T20:59:50.374Z
---
Measure each language on the same pinned bytes and projected work. Compare FDU lexer and scanner stage CPU, throughput, allocations, memory and storage to code-only and a comparable native frontend. Use the standard paired FDU performance loop, register comparable measurements and margins first, and publish positive, negative and inconclusive evidence. Keep the +3% unrequested-path gate separate from provisional 2x cold code-only CPU and the comparable-frontend screen. Report warm-cache reuse, edit and rewrite costs, and protective limits. Start with Python and extend as each scanner becomes runnable.

## Notes

PR #374 (e3abbb66) extends the guided parity stack with the reusable per-language benchmark matrix, hosted Lean header smoke, and adapter and graph-validator timing commands. Python, JavaScript, TypeScript and Rust pilots completed on the pinned original cohorts with exact output checks. Lean native replay and whole-worktree checks are pending hosted CI. Baseline FDU 0.7.0 summary and code CLI runs on three frozen cohorts and structural vs graph integrity validation on the retained JS output are recorded separately. The public graph end-to-end, warm-cache/edit behavior, and controlled non-regression gates remain open. Keep each run’s identity, resource scope and raw pairs with the performance evidence.

Benchmark layer at a0d230fa on PR #374. Astra Review A signed off on the resolved scope, CPU, provenance and marker issues. Hosted single-thread Lean smoke is run 47427760883. Local 12 graph integrity tests passed. Installed FDU CLI, Rust adapter, Python, JavaScript, TypeScript and graph validation pilots are retained. Repeat on a controlled host at the exact production graph build when that request is available.
