---
type: is
id: is-01m8qaqf9sqh9x79em6a34dj8j
title: Decide and implement one recency ranking for the recent view
kind: task
status: closed
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
child_order_hints:
  - is-01m8sd3qhs7gptt80sqzdkre1c
hold: null
hold_until: null
created_at: 2026-11-30T22:55:36.761Z
updated_at: 2026-12-01T18:15:44.441Z
started_at: 2026-11-30T23:34:23.593Z
closed_at: 2026-12-01T02:16:44.555Z
close_reason: "Done in PR #235 (claude/fdu-up-e6-recent-ranking, head b663e0ef), decided Q2 (a): recent ranks gitignored files last on every route, notes and counts what it passed over (ignored_demoted), schema fdu.report/13; goldens and parity re-read. CI green on every completed job at handoff (macOS still queued)."
resolution: null
duplicate_of: null
---
Gap G9 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md; review A1 on #223; #215 decision 4. The engine architecture's ranked-recency contract selects by ignored state, then time descending, then path, and says the demotion must apply in every branch (fdu-engine-architecture.md 790-845), but the recent report view ranks by time then path on every route (query_report.rs 5148-5200 at ffe42586; probe P10), so a newer ignored file outranks the caller's own work and callers merge two reports (ignored=exclude, then only). Decide one contract for every route (plan 2 open question), then implement it on the walked view; A3's descent (fdu-6wo3) serves whichever is decided. If ignored-last is adopted, the CLI's --view recent output changes where ignored files are newer: goldens re-read, changelog, report schema note.
