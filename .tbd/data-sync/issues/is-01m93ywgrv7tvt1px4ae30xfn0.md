---
type: is
id: is-01m93ywgrv7tvt1px4ae30xfn0
title: Record Python compiler admission separately from native extraction
kind: task
status: in_progress
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01m93znfz8hsn82ftd8hkw1fgc
parent_id: is-01m92wz91v7g6vq2kkxfbe5gfp
child_order_hints:
  - is-01m94081hxzqzhsy78k5h0efnv
hold: null
hold_until: null
created_at: 2026-12-05T20:38:46.810Z
updated_at: 2026-12-05T21:02:33.020Z
started_at: 2026-12-05T20:48:32.244Z
---
Add an explicit QA-only profile for CPython 3.12.13 compile(original_bytes, flags=0, dont_inherit=True, optimize=0). Preserve reference compiler refusal, UTF-8 projection eligibility, raw native projection outcome and operational failure as distinct observations while retaining zero-record files and prior comparator defaults. Replay original inventories and focused BOM, CR/LF, encoding, binding, malformed, and no-execution controls. Use as a prerequisite for the tentative isolated production provider design.
