---
type: is
id: is-01m8q1w3b40gpyej8z0r9htgzd
title: Structure accuracy harness (tier 3) and speed budget (tier 4)
kind: task
status: in_progress
priority: 2
version: 19
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8s31xnyv4k0d8tybz9ytyk4
  - type: blocks
    target: is-01m8s31y6bb4y0wg9dhdm4q7x1
  - type: blocks
    target: is-01m8q1v9mm7d15kzg61f3rfs1s
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
hold: null
hold_until: null
created_at: 2026-11-30T20:20:51.167Z
updated_at: 2026-12-03T03:23:04.985Z
started_at: 2026-12-03T03:22:58.189Z
---
Layer 5 of the plan: tiers 3 and 4 of its Testing Strategy (docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md). It grades the Python scanner from fdu-7osi, whose accuracy facets read unmeasured until this lands, and each later scanner. Its results become the accuracy table compiled into code-structure-v1's analyzer entry: per language and facet (entities, in_file_edges, imports, cross_file_edges), at_target, below_target, or unmeasured. Qualify results against the effective scanner and declared analyzer inputs, with the report’s strict matching and per-cell requirements.

- Package: tests/structure_accuracy/ is a Cargo package listed under [workspace] exclude in the root Cargo.toml, with its own Cargo.lock, which scripts/check-supply-chain.mjs reads beside the root lock so oracle crates keep the 14-day cool-off. Run by make structure-accuracy, not by make check.
- Corpora: pinned in corpora.toml (URL, commit, license, language, subpaths), fetched into FDU_CORPUS_DIR outside the checkout, never vendored. JavaScript: Node.js lib/ and Preact. TypeScript: TypeScript src/compiler/ and Excalidraw. Python: CPython Lib/ and Pydantic. Rust: this repository, Rust library/, and ripgrep. Lean: Mathlib and Lean core src/Init/.
- Oracles: oxc for JS/TS entities, oxc_semantic for in-file edges, oxc_resolver for imports; Python ast, symtable for in-file edges, and a filesystem finder over configured source roots for imports that never imports corpus modules; ra_ap_syntax for Rust entities, including public items with docs on this repository (rustdoc JSON needs nightly, so it is not used), and hand-labelled samples for Rust edges; .ilean declarations, references, and direct imports for Lean.
- Lean grading: names, ranges, and parents against .ilean. Kinds per kind, never pooled (a Mathlib sample is mostly theorems): against doc-gen4's declaration kinds on Lean core src/Init/ and one Mathlib subtree, or, where doc-gen4 is not run, a seeded hand-labelled sample stratified by kind, 300 per kind or every one of a rarer kind (no error in 300 rules out a 1% error rate at 95% confidence). Generated declarations are matched by range: a copy at an existing range counts once, a field-name range grades that field, and an unmatched one is excluded and counted in the report.
- Thresholds: 99% recall and precision for type and callable kinds; 98% for members, values, doc attachment, relations, and imports; 95% precision for resolved edges, with in-file and cross-file edges measured separately. Cross-file relationship edges are unmeasured except for Lean until fdu-q4hv gives a resolved oracle.
- Every disagreement becomes a tier 1 fixture or a known-limits.toml entry with construct, reason, and example. A seeded review sheet of 50 entities and 50 edges per corpus, read once per scanner version.
- Tier 4 on the same corpora with FDU_COUNTERS=1: a warm run reads no file; touching one file rescans exactly one, and, compared by key rather than id, the answer is unchanged outside that file's nodes, its ancestors' sizes and tallies, its edges, and ambiguous candidate counts its names change; alternating code and structure rereads nothing after the first run of each; the structure set's bytes per source MB, total, and write time after a one-file change, beside warm-load time; the marginal cost of structure over code recorded with make perf-record; --analyze=code must not regress (expected zero with the sink compiled away and the tally out of line).
