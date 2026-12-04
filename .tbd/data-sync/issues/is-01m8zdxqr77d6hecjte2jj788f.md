---
type: is
id: is-01m8zdxqr77d6hecjte2jj788f
title: Prove extractor ownership and bounded admission on independent fixtures
kind: task
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m8wjvyxfnwayh1p1jqyha5pv
hold: null
hold_until: null
review: null
created_at: 2026-12-04T02:25:23.206Z
updated_at: 2026-12-04T02:39:01.856Z
started_at: 2026-12-04T02:29:06.969Z
closed_at: 2026-12-04T02:39:01.855Z
close_reason: "Draft #296 passed 21 exact CI jobs in 47251946247 and Astra review at 6a736d6d. Eight executable contract tests exercise claims, deterministic bounded admission, duplicates, and idempotent replay. The parent design disposition and production registry/cache acceptance remain separate."
resolution: null
duplicate_of: null
---
Exercise pre-scan claim conflicts and bounded, deterministic per-file admission in an independent executable reference. Verify overlapping declarations and edges fail, duplicate occurrences add no counts, and reversing producer or declaration completion keeps the same source-first capped records. Exercise production acceptance later through the scanner and cache paths.
