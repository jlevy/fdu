---
type: is
id: is-01m93znfz8hsn82ftd8hkw1fgc
title: Qualify a private CPython compile-worker protocol before enabling the provider
kind: task
status: in_progress
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01m9413wm3zqg25k5rzc1hhr2c
parent_id: is-01m92wz91v7g6vq2kkxfbe5gfp
hold: null
hold_until: null
created_at: 2026-12-05T20:52:25.190Z
updated_at: 2026-12-05T23:20:40.614Z
started_at: 2026-12-05T21:34:49.313Z
---
Build a separately selected compile-only CPython 3.12.13 worker with small typed frames, isolated runtime, no executing source, and exact byte-preserving transfer. Validate version/identity, bounded request and reply transport, zero output on protocol faults, refusal versus operational failure, and ordinary modes unchanged. Start with the standalone endpoint and protocol tests. Reuse direct-child Rust supervision in the separate integration layer after review, and justify byte identity without adding unreviewed always-on dependencies.

## Notes

#456 exact 9eb789ce has both hosted workflows and local full make check pass plus independent A/B/C 7445826419/7445829660/7445833950. Raw protocol accepted/refused and version proof at 2,257 pinned originals, 573 other cases and 16 focused tests. Keep parent fdu-irim base-QA qualification visible; P2 fdu-oxvc exact supervisor corpus and production enablement are separate.
