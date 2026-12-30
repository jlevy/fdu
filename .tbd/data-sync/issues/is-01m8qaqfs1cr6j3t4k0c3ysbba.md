---
type: is
id: is-01m8qaqfs1cr6j3t4k0c3ysbba
title: A row says which ancestor makes it ignored (ignored_from), decided as Q12
kind: task
status: open
priority: 2
version: 12
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: null
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T22:55:37.249Z
updated_at: 2026-12-30T22:52:56.246Z
started_at: 2026-12-01T02:02:31.284Z
---
Gap G11 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md. Report and page rows carry only their own ignored flag (query_report.rs 1380 at ffe42586), so a caller that shows why a row is ignored rereads its ancestors with follow-up Lookups at another version and validates them against the journal. Decided 2026-12-01 as Q12 (as recommended): an opt-in RowShape field, the depth of the shallowest ignored path component (ignored_from); descendants of an ignored directory are ignored, so the caller derives the rest. Replaces plan 2's non-goal on ignored-ancestor lists in bounded form. Extends RowShape and the rows after the public-types step (fdu-o7xt).

## Notes

2026-12-30 (#516 2.5, Q12; PR #519 Review A, Q7): Opt-in ignored_from is 0-based first effectively ignored component depth (including the entry itself), explicitly distinguishing unrequested, unknown (controls disabled/refused), and known-unignored; keep rule-file and line provenance separate.
