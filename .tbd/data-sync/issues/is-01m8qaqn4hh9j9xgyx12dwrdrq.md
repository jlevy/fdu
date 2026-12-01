---
type: is
id: is-01m8qaqn4hh9j9xgyx12dwrdrq
title: "Proposal: read a File Rollup classification profile (decision 5)"
kind: task
status: in_progress
priority: 3
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T22:55:42.737Z
updated_at: 2026-12-01T02:10:36.241Z
started_at: 2026-12-01T02:10:36.241Z
---
Gap G38 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md; #215 F1 remainder and decision 5. #218 reads schema 5, but a future presentation-only registry change still needs an fdu release because the parser requires presentation fields and refuses unknown ones (classify/file_rollup_manifest.rs). Proposal: accept a classification profile at schemas 3 to 5 whose presentation fields are optional and skipped when present, so presentation never gates classification. Awaits the maintainer's decision.
