---
type: is
id: is-01mb9763m3b1ne48mt3b7wzmey
title: "PR #530 A4: Header and extractor scanners disagree on #if 0, #ifndef __cplusplus, #define quotes, and C-mode __cplusplus blocks (structure_c_header.rs:340-413, structure_c_cpp.rs:800-1089)"
kind: bug
status: closed
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2027-01-01-fdu-c-cpp-graph-extraction.md
delegate: antigravity-7b791e1d@spud10.local
labels: []
dependencies: []
parent_id: is-01mb97619xg8s611nv4fxq99wr
hold: null
hold_until: null
review: null
created_at: 2027-01-01T18:11:25.442Z
updated_at: 2027-01-01T20:29:58.163Z
started_at: 2027-01-01T18:14:32.016Z
closed_at: 2027-01-01T20:29:58.162Z
close_reason: "Fixed on Stack #529 (#527 0409a0a5e, #528 0fa69e912, #530 d0b0ea58c); verified by Pass 5 Apple Clang 21 AST oracle and 21/21 CI green; disposition posted at https://github.com/jlevy/fdu/pull/530#issuecomment-8290245840"
resolution: null
duplicate_of: null
---
Severity: High. PR #530 Review A (https://github.com/jlevy/fdu/pull/530#issuecomment-8287077892). Header and extractor scanners disagree on #if 0, #ifndef __cplusplus, #define quotes, and C-mode __cplusplus blocks (structure_c_header.rs:340-413, structure_c_cpp.rs:800-1089)
