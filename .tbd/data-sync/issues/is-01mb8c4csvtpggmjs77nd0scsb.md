---
type: is
id: is-01mb8c4csvtpggmjs77nd0scsb
title: C and C++ code-structure graph extraction (fdu-c-cpp)
kind: epic
status: in_progress
priority: 1
version: 12
spec_path: docs/project/specs/active/plan-2027-01-01-fdu-c-cpp-graph-extraction.md
delegate: antigravity-7b791e1d@spud10.local
labels:
  - graph-extraction
dependencies: []
child_order_hints:
  - is-01mb8c4db7hzpy6yg51wcte8fc
  - is-01mb8c4dvqxjcq75rbc63vb0nt
  - is-01mb8c4eanr9j0b2tdtd7vstdk
  - is-01mb8c4etw8ze3kwwbkr2ctsme
  - is-01mb95p0ykntz34zzv80m313ym
  - is-01mb95p9bgp053194qztw1gj08
  - is-01mb97619xg8s611nv4fxq99wr
hold: null
hold_until: null
created_at: 2027-01-01T10:18:37.754Z
updated_at: 2027-01-01T20:30:18.046Z
started_at: 2027-01-01T10:19:50.829Z
---
Add unified pure-Rust C and C++ code-structure graph extraction (fdu-c-cpp) across fdu-core, CLI, and Python with content-aware .h disambiguation and iterative validation on cpython, zstd, fmt, and electron/shell.

## Notes

Delivered end-to-end as formal GitHub Stack #529 (all 3 PRs 21/21 CI GREEN, draft pending user promotion/merge confirmation): #527 plan/c-cpp-graph-extraction (0409a0a5e), #528 feat/c-cpp-extractor-core (0fa69e912), #530 feat/c-cpp-surfaces-and-docs (d0b0ea58c). Deep Clang 21 AST oracle (Pass 5), Rust/doc audits, mandatory parser-qualification standard (docs/project/guides/parser-qualification.md), and both PR #530 reviews addressed and dispositioned (#issuecomment-8290244733, #issuecomment-8290245840). Implementation beads fdu-03rd, fdu-210u, fdu-3bqi, fdu-b12w and deferred follow-ups remain open.
