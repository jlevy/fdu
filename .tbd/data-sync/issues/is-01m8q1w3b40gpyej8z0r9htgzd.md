---
type: is
id: is-01m8q1w3b40gpyej8z0r9htgzd
title: "Spike: measure structure front ends against fdu's counter"
kind: task
status: open
priority: 2
version: 5
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
labels:
  - structure
dependencies:
  - type: blocks
    target: is-01m8q1w4q81cxzr1g2532p2ct0
  - type: blocks
    target: is-01m8qbdg4t3baejwn1a0g76sem
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-11-30T20:20:51.167Z
updated_at: 2026-11-30T23:09:27.858Z
---
Measure before choosing placement (PR #229 review A2, A4, A12, A14, A25). Run oxc_parser + oxc_semantic, ruff_python_parser, ra_ap_syntax, syn, and tree-sitter 0.26.x and 0.27 (Python, TypeScript, Rust grammars with fdu-owned queries) over the same real trees, recording: marginal wall time of extraction through fdu's content pipeline, end to end (a cold --analyze=code run reads content at about 51 MiB/s across workers, against the counter's 156 MB/s single-thread kernel figure); peak memory per file (every parser needs the whole file, unlike the 64 KiB chunked counter); extraction recall against a hand-checked sample; structure-record bytes per source megabyte on Linux and Mathlib against the sidecar caps (512 MiB, 5,000,000 records) and warm-load time; import-resolution and link-pass cost; build time and binary size. Exit criterion: each candidate placement wired into a branch where make check, make msrv, and make cross-lint pass, or the failure recorded. A cc build script fails cargo check for x86_64-pc-windows-msvc and i686-unknown-linux-gnu without cross C toolchains, and minimum-Rust 1.98 front ends raise the CLI and Python crates' minimum. Note tree-sitter 0.26's maintenance (no release since 2026-08-23) and that tree-sitter-language 0.1.8+ needs Rust 1.90. Follow the performance loop and record it in the ledger. No placement is preferred in advance; the plan (fdu-zhcm) decides.
