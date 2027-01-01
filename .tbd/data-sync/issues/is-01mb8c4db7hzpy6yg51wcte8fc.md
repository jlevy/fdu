---
type: is
id: is-01mb8c4db7hzpy6yg51wcte8fc
title: Implement pure-Rust C/C++ preprocessor-aware lexer, .h disambiguator, and unit tests
kind: feature
status: in_progress
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2027-01-01-fdu-c-cpp-graph-extraction.md
delegate: antigravity-7b791e1d@spud10.local
labels:
  - graph-extraction
dependencies:
  - type: blocks
    target: is-01mb8c4dvqxjcq75rbc63vb0nt
parent_id: is-01mb8c4csvtpggmjs77nd0scsb
hold: null
hold_until: null
created_at: 2027-01-01T10:18:38.310Z
updated_at: 2027-01-01T12:05:45.680Z
started_at: 2027-01-01T10:19:51.201Z
---
Build O(N) C/C++ lexer preserving original byte spans across backslash line splices, comments, raw strings, char literals vs digit separators, preprocessor directives (#include, #define, #if 0, #if/#else/#endif branch snapshots), and comment/directive-aware classify_c_or_cpp_header.

## Notes

Delivered on Stack #529 PR #528 (branch feat/c-cpp-extractor-core, commit 049e5779c). Local make check and make cross-lint (5/5 targets) passed; 3-pass oracle validation converged across cpython (1,154 files), zstd (282), fmt (77), and electron/shell (703) against clang/clang++ and tree-sitter. Left open pending PR #528 merge.
