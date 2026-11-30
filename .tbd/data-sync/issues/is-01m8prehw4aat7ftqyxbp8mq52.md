---
type: is
id: is-01m8prehw4aat7ftqyxbp8mq52
title: Read File Rollup registry schema 5 (chroma_ratio)
kind: bug
status: closed
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8preh7828b7k7bfbe4bac01
hold: null
hold_until: null
created_at: 2026-11-30T17:36:10.116Z
updated_at: 2026-11-30T20:23:28.348Z
started_at: 2026-11-30T17:36:15.482Z
closed_at: 2026-11-30T19:50:03.881Z
close_reason: "Fixed in 467d6f95 (draft PR #218, stack #221)."
resolution: null
duplicate_of: null
---
The File Rollup registry's schema 5 adds one family field, chroma_ratio: a presentation value in [0, 1] that requires a deviation, the chroma counterpart of lightness_rank. file_rollup_manifest.rs reads schemas 3 and 4 only, so the current recommended registry is refused at open with 'unsupported schema_version 5' (or 'unknown family field chroma_ratio'). Read schema 5, validate chroma_ratio by shape like the other presentation fields, refuse it under schemas 3 and 4 as icon is refused under 3, and keep it out of the fingerprint.

## Notes

Fixed in 467d6f95 on claude/metabrowser-up-1-correctness, draft PR #218 (stack #221).
