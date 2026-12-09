---
type: is
id: is-01m93ywgrv7tvt1px4ae30xfn0
title: Record Python compiler admission separately from native extraction
kind: task
status: closed
priority: 2
version: 7
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01m93znfz8hsn82ftd8hkw1fgc
parent_id: is-01m92wz91v7g6vq2kkxfbe5gfp
child_order_hints:
  - is-01m94081hxzqzhsy78k5h0efnv
  - is-01m940cnn4m5cpxbx02xqhv94f
hold: null
hold_until: null
review: null
created_at: 2026-12-05T20:38:46.810Z
updated_at: 2026-12-09T00:12:05.186Z
started_at: 2026-12-05T20:48:32.244Z
closed_at: 2026-12-09T00:12:05.186Z
close_reason: "Delivered and verified on Stack #458 in ready PR #454 (dda71a4c1, 23/23 CI green, Reviews A/C/E + dispositions) and PR #461 (c18846db6)."
resolution: null
duplicate_of: null
---
Add an explicit QA-only profile for CPython 3.12.13 compile(original_bytes, flags=0, dont_inherit=True, optimize=0). Preserve reference compiler refusal, UTF-8 projection eligibility, raw native projection outcome and operational failure as distinct observations while retaining zero-record files and prior comparator defaults. Replay original inventories and focused BOM, CR/LF, encoding, binding, malformed, and no-execution controls. Use as a prerequisite for the tentative isolated production provider design.

## Notes

Initial #454 e3b08564 and repaired b1d153f1 deliver selected CPython QA with separate compiler, encoding, raw declaration and alias extraction and operational outcomes. All 2,830 retained compiler decisions matched under the same runtime. Six source receipts cover 2,257 originals per projection. CPython Lib yielded 1,787 exact supported files, 17 compile refusals, and three accepted non-UTF-8 source exclusions. Eight compiler-refused sources are accepted by the raw declaration probe (14 rows). Independent senior A identified raw extraction recursion abort; repair retains all adjacent rows, records and explicit unavailable. Seven checks, real three-file replay, legacy fixtures and workflow-policy passed. Exact current review and CI pending; no production enablement.
