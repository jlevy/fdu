---
type: is
id: is-01m8qaqkynp2y5m6q7z6j7w89z
title: Export the opened-root bounds from fdu.opened
kind: task
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T22:55:41.525Z
updated_at: 2026-12-01T02:16:43.000Z
started_at: 2026-11-30T23:34:23.585Z
closed_at: 2026-12-01T02:16:43.000Z
close_reason: "Done in PR #231 (claude/fdu-up-e2-exported-bounds, head 10b1fd11): fdu.opened exports every opened-root bound from the native module; Rust MAX_CONTINUATIONS made public; tests hold Python values to the Rust constants and to the engine's refusals. CI green on every completed job at handoff (macOS jobs still queued in the repository backlog)."
resolution: null
duplicate_of: null
---
Gap G35 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md; #215 F24. Python exports only MAX_WATCH_INTERVAL_SECONDS (fdu-py/src/lib.rs 1576 at ffe42586; probe P11), so callers hardcode the page-row, projection, work, dirty-path, issue, continuation, and priority-path bounds (16, 4,096, 1,000,000, 256, 64, 1,024). Export each bound fdu-core defines as a constant from fdu.opened, generated from or tested against the Rust values.
