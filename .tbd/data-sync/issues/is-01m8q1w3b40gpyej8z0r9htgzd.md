---
type: is
id: is-01m8q1w3b40gpyej8z0r9htgzd
title: "Spike: measure structure front ends against fdu's counter"
kind: task
status: open
priority: 2
version: 1
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
labels:
  - structure
dependencies: []
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-11-30T20:20:51.167Z
updated_at: 2026-11-30T20:20:51.167Z
---
Before choosing, run oxc_parser + oxc_semantic, ruff_python_parser, ra_ap_syntax, syn, and tree-sitter (Python, TypeScript, Rust grammars with fdu-owned queries) over the same real trees, recording bytes per second, peak memory, extraction recall against a hand-checked sample, build time, and binary size, beside fdu's own counter (about 156 MB/s on one thread in the 2026-08 engine decision). Follow the performance loop and record it in the ledger. Decides between native front ends plus tree-sitter for extension, and tree-sitter everywhere. Note minimum Rust: oxc, ruff, ra_ap_* need 1.98, tree-sitter 0.27 needs 1.90; fdu is 1.85.
