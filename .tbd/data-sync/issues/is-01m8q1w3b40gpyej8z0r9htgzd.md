---
type: is
id: is-01m8q1w3b40gpyej8z0r9htgzd
title: "Spike: measure structure front ends against fdu's counter"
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
created_at: 2026-11-30T20:20:51.167Z
updated_at: 2026-11-30T20:25:24.327Z
---
Before choosing, run oxc_parser + oxc_semantic, ruff_python_parser, ra_ap_syntax, syn, and tree-sitter 0.26.x and 0.27 (Python, TypeScript, Rust grammars with fdu-owned queries) over the same real trees, recording bytes per second, peak memory, extraction recall against a hand-checked sample, build time, and binary size, beside fdu's own counter (about 156 MB/s on one thread in the 2026-08 engine decision). Follow the performance loop and record it in the ledger. Decides between the core variant (tree-sitter 0.26.x and syn inside fdu-core, Rust 1.85) and the hybrid (native front ends in a fourth crate, Rust 1.98); prefer the core variant unless the native front ends are clearly better.
