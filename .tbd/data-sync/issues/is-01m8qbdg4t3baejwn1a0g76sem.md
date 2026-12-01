---
type: is
id: is-01m8qbdg4t3baejwn1a0g76sem
title: "Plan: code structure tier placement, schema, and bounds"
kind: task
status: open
priority: 2
version: 3
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8q1w4q81cxzr1g2532p2ct0
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-11-30T23:07:38.507Z
updated_at: 2026-12-01T00:31:28.879Z
---
PR #229 review A4, A5, A7, A13, A14, A17. Write the implementation plan before fdu-7osi, from the spike evidence (fdu-mxr2, fdu-3nno, fdu-q4hv) and the content-cache decision (fdu-mla0). With fdu's minimum Rust moving to 1.100 (fdu-otdl), the default placement is the native front ends (oxc, the ruff parser, ra_ap_syntax) inside fdu-core behind a deletable build feature, with tree-sitter for later languages behind its own build feature or in a sibling tool because it compiles C; the fallback is Option E, a sibling tool on fdu-core, if dependency weight or weekly upgrade churn proves too high. Settle: the symbol key and its disambiguator (overloads, impls, redefinitions, unnamed instances); per-file chunks or a whole export; how display bounds and selection treat edges; aggregated edges with counts by default; which import edges fdu resolves per language and what configuration that reads; the link pass's bound; the per-file memory model and how a size cap shows in coverage; whether symbol and edge tables get their own schema family; how front-end upgrades interact with fdu's minimum Rust; and which adapters (fdu-gjdc) are fdu formats.
