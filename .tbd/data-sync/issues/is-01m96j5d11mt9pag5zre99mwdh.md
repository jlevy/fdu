---
type: is
id: is-01m96j5d11mt9pag5zre99mwdh
title: "Buffer GraphWriter per-record output and reuse graph keys/hex scratch (PR #419 G1/G2, PR #428 J1)"
kind: task
status: closed
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m9041rg2sx73ekzwac6fx577
review: null
created_at: 2026-12-06T20:54:09.565Z
updated_at: 2026-12-07T06:20:59.500Z
closed_at: 2026-12-07T06:20:59.500Z
close_reason: "Resolved on Stack #458 in PR #478 (6f380df79): batched GraphWriter writes with JsonSink<String> + 64 KiB cap, LUT path_identity::push_tagged_os_identity, and EntryKeyCache raw-byte parent reuse; 23/23 CI green, Round-2 Review D approved."
resolution: null
duplicate_of: null
---
Tracked from PR #419 Review G (performance, https://github.com/jlevy/fdu/pull/419#issuecomment-7464733846) and PR #428 Review J (performance, https://github.com/jlevy/fdu/pull/428#issuecomment-7464736973), surviving unmodified at stack tip b484a258e: (1) #419 G1 (Medium): GraphWriter::record (crates/fdu-core/src/graph/graph_writer.rs:59-100) constructs a fresh JsonSink per record and performs ~200-300 1..4-byte dynamic-dispatched write_all calls per node; retain a reusable per-record String buffer + JsonSink frame stack and flush once per record preserving first-error/writes_after_failure==0 semantics. (2) #419 G2 (Low): pre-allocate hex_bytes in path_identity.rs:37-43 with a 16-byte lookup table and reuse parent_key across siblings in graph_export.rs:99-118. (3) #428 J1 (Low): compute file.key() once per file and reuse scratch buffer in graph_python_export.rs:128-145,202-242. Forward fix lands on Stack #458.
