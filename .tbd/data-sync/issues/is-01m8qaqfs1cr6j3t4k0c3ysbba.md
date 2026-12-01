---
type: is
id: is-01m8qaqfs1cr6j3t4k0c3ysbba
title: "Proposal: a row says which ancestor makes it ignored"
kind: task
status: in_progress
priority: 3
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T22:55:37.249Z
updated_at: 2026-12-01T02:10:36.214Z
started_at: 2026-12-01T02:02:31.284Z
---
Gap G11 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md. Report and page rows carry only their own ignored flag (query_report.rs 1380 at ffe42586), so a caller that shows why a row is ignored rereads its ancestors with follow-up Lookups at another version and validates them against the journal. Proposal: an opt-in RowShape field, the depth of the shallowest ignored path component (ignored_from); descendants of an ignored directory are ignored, so the caller derives the rest. Replaces plan 2's non-goal on ignored-ancestor lists in bounded form. Awaits the maintainer's decision.
