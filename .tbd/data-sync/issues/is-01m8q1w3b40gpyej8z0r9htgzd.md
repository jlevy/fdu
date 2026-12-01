---
type: is
id: is-01m8q1w3b40gpyej8z0r9htgzd
title: "Spike: measure structure front ends against fdu's counter"
kind: task
status: open
priority: 2
version: 6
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
updated_at: 2026-12-01T00:31:28.165Z
---
Measure the structure front ends at the 1.100 minimum (fdu-otdl), before the plan (fdu-zhcm) fixes placement. Default candidate: the native front ends inside fdu-core behind a deletable build feature -- oxc_parser + oxc_semantic (TypeScript, JavaScript), ruff_python_parser (Python), ra_ap_syntax (Rust) -- which resolve to 142 pure-Rust crates (no cc, cmake, bindgen, or -sys), 129 of them new to fdu. Compare one tree-sitter 0.27 grammar with fdu-owned queries as the extension path. Record: marginal wall time of extraction through fdu's content pipeline, end to end (a cold --analyze=code run reads content at 41-61 MiB/s across workers, against the counter's 156 MB/s single-thread kernel figure); peak memory per file (every parser needs the whole file, unlike the 64 KiB chunked counter); extraction recall against a hand-checked sample; structure-record bytes per source megabyte on Linux and Mathlib against the sidecar caps (512 MiB, 5,000,000 records) and warm-load time; import-resolution and link-pass cost; build time, binary size, and compile time added to make check. Exit criterion: the candidate wired into a branch where make check, make msrv, and make cross-lint pass; tree-sitter's cc build script is expected to fail the Windows and i686 cross checks without cross C toolchains, so record that rather than wiring it into the default build. Follow the performance loop and record it in the ledger. If weight or churn is too high, Option E (a sibling tool on fdu-core) is the fallback.
