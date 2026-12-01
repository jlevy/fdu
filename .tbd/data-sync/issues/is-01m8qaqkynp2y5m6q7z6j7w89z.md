---
type: is
id: is-01m8qaqkynp2y5m6q7z6j7w89z
title: Export the opened-root bounds from fdu.opened
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T22:55:41.525Z
updated_at: 2026-11-30T23:34:23.585Z
started_at: 2026-11-30T23:34:23.585Z
---
Gap G35 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md; #215 F24. Python exports only MAX_WATCH_INTERVAL_SECONDS (fdu-py/src/lib.rs 1576 at ffe42586; probe P11), so callers hardcode the page-row, projection, work, dirty-path, issue, continuation, and priority-path bounds (16, 4,096, 1,000,000, 256, 64, 1,024). Export each bound fdu-core defines as a constant from fdu.opened, generated from or tested against the Rust values.
