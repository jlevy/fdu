---
type: is
id: is-01mb8c4dvqxjcq75rbc63vb0nt
title: Implement C/C++ declaration/relation parser, StructureLanguage::C/Cpp, and graph export .h integration
kind: feature
status: open
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2027-01-01-fdu-c-cpp-graph-extraction.md
labels:
  - graph-extraction
dependencies:
  - type: blocks
    target: is-01mb8c4eanr9j0b2tdtd7vstdk
parent_id: is-01mb8c4csvtpggmjs77nd0scsb
created_at: 2027-01-01T10:18:38.838Z
updated_at: 2027-01-01T10:18:39.316Z
---
Implement scope-aware C89-C23 and C++11-C++23 declaration and relation extraction in structure_c_cpp.rs, add StructureLanguage::C and StructureLanguage::Cpp in structure.rs and structure_preflight.rs, integrate verified-source .h disambiguation and resolved language tagging in graph_structure_export.rs, and update cli_graph_export_contract.rs.
