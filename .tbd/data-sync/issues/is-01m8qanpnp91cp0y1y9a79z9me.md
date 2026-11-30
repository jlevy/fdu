---
type: is
id: is-01m8qanpnp91cp0y1y9a79z9me
title: "PR #223 A1: A3's ranked recent would change what the recent view answers (High)"
kind: bug
status: closed
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qan6bs7g5b5n6xhaghr22m
hold: null
hold_until: null
created_at: 2026-11-30T22:54:38.774Z
updated_at: 2026-11-30T23:21:18.323Z
started_at: 2026-11-30T22:54:45.930Z
closed_at: 2026-11-30T23:21:18.323Z
close_reason: "Fixed in 452aabe (head 06877d3): A3's descent reproduces the recent view's order today; ignored-last ranking is plan 2's G9 (fdu-lzxo) with Q2; the engine architecture states the view and the contract differ until Q2 decides."
resolution: null
duplicate_of: null
---
High. Plan 1 lines 40, 74-75, 366-370 at ed367083. A3's descent visits unignored bounds before ignored ones, but the recent report view ranks by time then path on every route (query_report.rs sort_rows_by on main), so the descent would change answers contrary to 'None of this changes an answer'. Fix: A3 reproduces today's order; whether recent ranks ignored entries last (the engine architecture's ranked-recency contract, fdu-engine-architecture.md 790-845) becomes an explicit decision in plan 2 with its own open question and golden review. PR #223, review https://github.com/jlevy/fdu/pull/223#issuecomment-7294021912
