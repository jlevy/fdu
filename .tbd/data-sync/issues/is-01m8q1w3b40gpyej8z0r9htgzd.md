---
type: is
id: is-01m8q1w3b40gpyej8z0r9htgzd
title: Structure accuracy harness (tier 3) and speed budget (tier 4)
kind: task
status: open
priority: 2
version: 14
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8qbdg4t3baejwn1a0g76sem
  - type: blocks
    target: is-01m8s31xnyv4k0d8tybz9ytyk4
  - type: blocks
    target: is-01m8s31y6bb4y0wg9dhdm4q7x1
  - type: blocks
    target: is-01m8q1v9mm7d15kzg61f3rfs1s
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-11-30T20:20:51.167Z
updated_at: 2026-12-01T15:20:12.145Z
---
Tiers 3 and 4 of the plan's Testing Strategy (docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md). Build tests/structure_accuracy/ with its own lock file, so oracle crates never enter the engine's dependency graph, run by make structure-accuracy and not by make check. A manifest, corpora.toml, pins each repository by URL, commit, license, language, and subpaths; corpora are fetched into FDU_CORPUS_DIR outside the checkout and never vendored. Corpora and oracles: JavaScript on Node.js lib/ and Preact, oxc with JS/JSX source types; TypeScript on TypeScript src/compiler/ and Excalidraw, oxc with TS/TSX; Python on CPython Lib/ and Pydantic, ast plus symtable for edges; Rust on this repository, Rust library/, and ripgrep, ra_ap_syntax with a hand-labelled edge sample; Lean 4 on Mathlib and Lean core src/Init/, .ilean declarations and references. Map each oracle tree through the entity model and scope rule; compare entities by file, kind, name, parent, start line and edges by kind and endpoints. Write per-corpus JSON and a generated Markdown accuracy report committed as evidence; fail below 99% (type and callable kinds), 98% (members, values, docs, relations, imports), 95% precision for resolved edges. Every disagreement becomes a tier 1 fixture or an entry in known-limits.toml with construct, reason, and example. Write a seeded review sheet of 50 entities and 50 edges per corpus for a human pass per scanner version. Tier 4 on the same corpora with FDU_COUNTERS=1: a warm run reads no file, touching one file rescans exactly one, alternating code and structure rereads nothing, and the marginal cost of structure over code is recorded with make perf-record; --analyze=code must not regress.
