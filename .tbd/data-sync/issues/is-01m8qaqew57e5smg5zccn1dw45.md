---
type: is
id: is-01m8qaqew57e5smg5zccn1dw45
title: A refresh that finds nothing changed commits at most once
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
created_at: 2026-11-30T22:55:36.324Z
updated_at: 2026-11-30T23:34:23.588Z
started_at: 2026-11-30T23:34:23.588Z
---
Gap G8 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md. Refreshing an unchanged file moves the version twice through two state-only commits (freshness fresh to reconciling, then verified and back to fresh; probe P1), so every version-keyed cache and pin downstream invalidates twice per no-op hint. The existing test checks only that no fact commit happens (opened.rs 5781-5795 at ffe42586). Commit nothing, or one Verified, when a refreshed set verifies unchanged in one step; bracket only directory walks. Opened-session goldens change; each changed line is read.
