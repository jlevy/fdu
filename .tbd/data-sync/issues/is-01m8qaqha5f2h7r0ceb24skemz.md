---
type: is
id: is-01m8qaqha5f2h7r0ceb24skemz
title: "Proposal: a groups tally view"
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
created_at: 2026-11-30T22:55:38.821Z
updated_at: 2026-12-01T02:10:36.228Z
started_at: 2026-12-01T02:10:36.228Z
---
Gap G15 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md. The registry has kinds, families, and groups, and U2 selects by group, but there is a types and a families view and no groups view, so a caller presenting groups folds types rows itself by parsing the registry. Proposal: a groups view (or a group column on types rows) on every surface, held to one query, one answer: a summary under group_ids = [g] equals the groups row for g. Awaits the maintainer's decision (a new view on every surface).
