---
type: is
id: is-01m8q1w3b40gpyej8z0r9htgzd
title: Structure scanner oracle harness and speed budget
kind: task
status: open
priority: 2
version: 8
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8q1w4q81cxzr1g2532p2ct0
  - type: blocks
    target: is-01m8qbdg4t3baejwn1a0g76sem
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-11-30T20:20:51.167Z
updated_at: 2026-12-01T01:55:33.034Z
---
Build the accuracy and speed harness for the fdu-owned structure scanners (plan: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md, phase 2). Oracles run outside the engine's dependency graph, with their own lock file, driven by a Make target that make check does not run: Python's ast module for Python; oxc for TypeScript and JavaScript; ra_ap_syntax for Rust; the declarations in Mathlib's .ilean files for Lean. Corpora: the CPython standard library and one large application; the TypeScript compiler's sources and one React application; this repository and a large crate set; Mathlib. Report recall and precision per language for definitions, doc attachment, and imports (targets 99%, 98%, 98%), each disagreement fixed or reduced to a minimal file and recorded as a known limit. Speed budget: the marginal cost of --analyze=code,structure over --analyze=code, cold and warm, on this repository, a large TypeScript tree, and Mathlib, under the performance loop and recorded in the ledger; --analyze=code alone must not regress. The native parser crates are oracles only and never enter fdu-core; their binary and build cost is measured in docs/project/research/evidence/code-structure-encodings-2026-11-30.md.
