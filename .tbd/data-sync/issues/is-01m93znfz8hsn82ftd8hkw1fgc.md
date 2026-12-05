---
type: is
id: is-01m93znfz8hsn82ftd8hkw1fgc
title: Qualify a private CPython compile-worker protocol before enabling the provider
kind: task
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
labels: []
dependencies: []
parent_id: is-01m92wz91v7g6vq2kkxfbe5gfp
created_at: 2026-12-05T20:52:25.190Z
updated_at: 2026-12-05T20:52:25.190Z
---
Build a separately selected compile-only CPython 3.12.13 worker with small typed frames, isolated runtime, no executing source, and exact byte-preserving transfer. Validate version/identity, bounded request and reply transport, zero output on protocol faults, refusal versus operational failure, and ordinary modes unchanged. Start with the standalone endpoint and protocol tests. Reuse direct-child Rust supervision in the separate integration layer after review, and justify byte identity without adding unreviewed always-on dependencies.
