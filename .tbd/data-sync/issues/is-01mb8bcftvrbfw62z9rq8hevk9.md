---
type: is
id: is-01mb8bcftvrbfw62z9rq8hevk9
title: "Spike: evaluate C and C++ parser libraries and prototype pure-Rust C/C++ structure extraction"
kind: task
status: closed
priority: 1
version: 3
delegate: antigravity-7b791e1d@spud10.local
labels:
  - structure
dependencies: []
hold: null
hold_until: null
review: null
created_at: 2027-01-01T10:05:34.421Z
updated_at: 2027-01-01T10:15:31.718Z
started_at: 2027-01-01T10:07:08.575Z
closed_at: 2027-01-01T10:15:31.718Z
close_reason: "Spike complete: empirically evaluated tree-sitter-c/cpp (breaks make cross-lint on 4/5 CROSS_TARGETS on Rust 1.100.0, adds 24 crates + 4.4 MiB binary, 1.9-3.8 MiB/s throughput, and emits syntax ERROR nodes on 68.5% of cpython, 44.4% of zstd, 53.2% of fmt, and 15.9% of electron/shell), lang-c (C11 only, unmaintained since 2023, requires external cpp), and clang-sys/clang-ast (requires system LLVM + compile_commands.json). Verified Apple clang/clang++ -Xclang -ast-dump=json as independent compiler AST oracle and ts-probe as independent CST oracle across cpython, zstd, fmt, and electron/shell; verified comment/string/directive-aware .h C-vs-C++ disambiguation across 1,165 real headers. Selected in-tree pure-Rust CCppExtractor (structure_c_cpp.rs) with iterative real-world corpus validation."
resolution: null
duplicate_of: null
---
