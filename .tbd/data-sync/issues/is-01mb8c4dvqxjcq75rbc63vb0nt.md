---
type: is
id: is-01mb8c4dvqxjcq75rbc63vb0nt
title: Implement C/C++ declaration/relation parser, StructureLanguage::C/Cpp, and graph export .h integration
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
    target: is-01mb8c4eanr9j0b2tdtd7vstdk
parent_id: is-01mb8c4csvtpggmjs77nd0scsb
hold: null
hold_until: null
created_at: 2027-01-01T10:18:38.838Z
updated_at: 2027-01-01T12:05:46.023Z
started_at: 2027-01-01T10:19:51.657Z
---
Implement scope-aware C89-C23 and C++11-C++23 declaration and relation extraction in structure_c_cpp.rs, add StructureLanguage::C and StructureLanguage::Cpp in structure.rs and structure_preflight.rs, integrate verified-source .h disambiguation and resolved language tagging in graph_structure_export.rs, and update cli_graph_export_contract.rs.

## Notes

Delivered on Stack #529 PR #528 (branch feat/c-cpp-extractor-core, commit 049e5779c). Local make check and make cross-lint (5/5 targets) passed; 3-pass oracle validation converged across cpython (1,154 files), zstd (282), fmt (77), and electron/shell (703) against clang/clang++ and tree-sitter. Left open pending PR #528 merge.
