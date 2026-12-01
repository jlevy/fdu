---
type: is
id: is-01m8qaqew57e5smg5zccn1dw45
title: A refresh that finds nothing changed commits at most once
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
created_at: 2026-11-30T22:55:36.324Z
updated_at: 2026-12-01T02:16:43.766Z
started_at: 2026-11-30T23:34:23.588Z
closed_at: 2026-12-01T02:16:43.766Z
close_reason: "Done in PR #233 (claude/fdu-up-e4-quiet-refresh, head b602a241): a refresh opens and closes its passes together and announces only retained-directory walks; an unchanged file refresh commits one Verified transition. Opened-session goldens read and regenerated. CI green on every completed job at handoff (macOS still queued)."
resolution: null
duplicate_of: null
---
Gap G8 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md. Refreshing an unchanged file moves the version twice through two state-only commits (freshness fresh to reconciling, then verified and back to fresh; probe P1), so every version-keyed cache and pin downstream invalidates twice per no-op hint. The existing test checks only that no fact commit happens (opened.rs 5781-5795 at ffe42586). Commit nothing, or one Verified, when a refreshed set verifies unchanged in one step; bracket only directory walks. Opened-session goldens change; each changed line is read.
