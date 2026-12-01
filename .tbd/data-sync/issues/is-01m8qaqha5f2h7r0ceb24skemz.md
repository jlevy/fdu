---
type: is
id: is-01m8qaqha5f2h7r0ceb24skemz
title: A groups tally view, decided as Q19
kind: task
status: open
priority: 3
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: null
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T22:55:38.821Z
updated_at: 2026-12-01T02:11:35.383Z
started_at: 2026-12-01T02:10:36.228Z
---
Gap G15 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md. The registry has kinds, families, and groups, and U2 selects by group, but there is a types and a families view and no groups view, so a caller presenting groups folds types rows itself by parsing the registry. Decided 2026-12-01 as Q19 (as recommended): a groups view on every surface, so each registry level is both a selection (U2) and a tally, held to one query, one answer: a summary under group_ids = [g] equals the groups row for g. Extends ViewSpec and Section after the public-types step (fdu-o7xt).
