---
type: is
id: is-01mb8c4eanr9j0b2tdtd7vstdk
title: Iterate C/C++ parser accuracy across cpython, zstd, fmt, and electron/shell against clang and tree-sitter oracles
kind: task
status: in_progress
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2027-01-01-fdu-c-cpp-graph-extraction.md
delegate: antigravity-7b791e1d@spud10.local
labels:
  - graph-extraction
dependencies:
  - type: blocks
    target: is-01mb8c4etw8ze3kwwbkr2ctsme
parent_id: is-01mb8c4csvtpggmjs77nd0scsb
hold: null
hold_until: null
created_at: 2027-01-01T10:18:39.316Z
updated_at: 2027-01-01T12:05:46.349Z
started_at: 2027-01-01T10:19:52.162Z
---
Run multi-pass differential validation comparing fdu --extract=graph against clang/clang++ -Xclang -ast-dump=json and tree-sitter-c/cpp across cpython (1,154 files), zstd (284 files), fmt (77 files), and electron/shell (703 files). Fix every real-world edge case discovered, add permanent regression tests in structure_c_cpp.rs, and record convergence metrics.

## Notes

Delivered on Stack #529 PR #528 (branch feat/c-cpp-extractor-core, commit 049e5779c). Local make check and make cross-lint (5/5 targets) passed; 3-pass oracle validation converged across cpython (1,154 files), zstd (282), fmt (77), and electron/shell (703) against clang/clang++ and tree-sitter. Left open pending PR #528 merge.
