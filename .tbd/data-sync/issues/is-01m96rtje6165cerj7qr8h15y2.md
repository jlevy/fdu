---
type: is
id: is-01m96rtje6165cerj7qr8h15y2
title: "Reduce Python declaration worker IPC framing allocations, double JSON parse, and unbuffered reads (PR #433 D1-D4)"
kind: bug
status: closed
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041rg2sx73ekzwac6fx577
review: null
created_at: 2026-12-06T22:50:34.821Z
updated_at: 2026-12-07T06:21:00.851Z
closed_at: 2026-12-07T06:21:00.851Z
close_reason: "Resolved on Stack #458 in PR #478 (6f380df79): pre-sized RequestFrame with proportional JSON escape headroom, single-pass DeserializeSeed/Cow wire decode, and bounded BufReader; 23/23 CI green, Round-2 Review D approved."
resolution: null
duplicate_of: null
---
Tracked from PR #433 Review D (performance, https://github.com/jlevy/fdu/pull/433#issuecomment-7466398230), surviving at stack tip b484a258e: (1) D1 (Medium, graph_python_worker_wire.rs:136-142): pre-reserve RequestFrame buffer capacity from request.source.len() (or reuse scratch buffer) instead of starting at capacity 4. (2) D2 (Medium, graph_python_worker_wire.rs:209-227,284-328): avoid double JSON parse and owned String allocation per declaration name by deserializing Cow<'de, str> and building Vec<PythonDeclaration> directly in a single Visitor pass. (3) D3 (Low, graph_python_worker_wire.rs:42-59,146-164): wrap worker ChildStdout in BufReader and avoid zero-filling payload before read. (4) D4 (Low, crates/fdu-core/Cargo.toml:57-58): measure/audit always-on serde/serde_json compile-time and binary-size impact for --no-default-features consumers. Forward fix lands on Stack #458.
