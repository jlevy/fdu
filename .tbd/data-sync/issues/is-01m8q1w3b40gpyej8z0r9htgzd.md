---
type: is
id: is-01m8q1w3b40gpyej8z0r9htgzd
title: Structure scanner oracle harness and speed budget
kind: task
status: open
priority: 2
version: 9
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
updated_at: 2026-12-01T05:58:19.547Z
---
Build the accuracy and speed harness for the fdu-owned structure scanners (plan: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md, phase 2, Testing Strategy). Oracles run outside the engine's dependency graph, with their own lock file, driven by a Make target that make check does not run. Five languages, each on its own corpus: JavaScript (Node.js lib/ and one JSX application) and TypeScript (the TypeScript compiler's src/ and one TSX application) against oxc with the matching source type; Python (CPython standard library and one typed application) against ast and symtable; Rust (this repository and the Rust standard library's library/) against ra_ap_syntax; Lean 4 (Mathlib) against its .ilean declarations and reference graph. The harness walks each oracle tree with the plan's entity model mapping and scope rule and reports recall and precision per language and per kind: 99% for type and callable kinds, 98% for fields, variants, constants, variables, doc attachment, relations, and imports. Relationship edges are compared with oracles that resolve names (oxc_semantic, symtable, .ilean; a hand-labelled sample for Rust), with 95% precision for edges marked resolved. Speed budget: the marginal cost of --analyze=code,structure over --analyze=code, cold and warm, on each corpus, under the performance loop and recorded in the ledger; --analyze=code alone must not regress. The native parsers are oracles only and never enter fdu-core.
