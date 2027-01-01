---
type: is
id: is-01mb8c4db7hzpy6yg51wcte8fc
title: Implement pure-Rust C/C++ preprocessor-aware lexer, .h disambiguator, and unit tests
kind: feature
status: open
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2027-01-01-fdu-c-cpp-graph-extraction.md
labels:
  - graph-extraction
dependencies:
  - type: blocks
    target: is-01mb8c4dvqxjcq75rbc63vb0nt
parent_id: is-01mb8c4csvtpggmjs77nd0scsb
created_at: 2027-01-01T10:18:38.310Z
updated_at: 2027-01-01T10:18:38.838Z
---
Build O(N) C/C++ lexer preserving original byte spans across backslash line splices, comments, raw strings, char literals vs digit separators, preprocessor directives (#include, #define, #if 0, #if/#else/#endif branch snapshots), and comment/directive-aware classify_c_or_cpp_header.
