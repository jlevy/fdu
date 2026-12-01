---
type: is
id: is-01m8qaqfs1cr6j3t4k0c3ysbba
title: A row says which ancestor makes it ignored (ignored_from), decided as Q12
kind: task
status: open
priority: 2
version: 9
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: null
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T22:55:37.249Z
updated_at: 2026-12-01T23:02:35.972Z
started_at: 2026-12-01T02:02:31.284Z
---
Gap G11 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md. Report and page rows carry only their own ignored flag (query_report.rs 1380 at ffe42586), so a caller that shows why a row is ignored rereads its ancestors with follow-up Lookups at another version and validates them against the journal. Decided 2026-12-01 as Q12 (as recommended): an opt-in RowShape field, the depth of the shallowest ignored path component (ignored_from); descendants of an ignored directory are ignored, so the caller derives the rest. Replaces plan 2's non-goal on ignored-ancestor lists in bounded form. Extends RowShape and the rows after the public-types step (fdu-o7xt).

## Notes

2026-12-01, Q24 (decided by the maintainer on review A of jlevy/metabrowser#1003, https://github.com/jlevy/metabrowser/pull/1003#issuecomment-7325462255): G11 moves into Must Land Before an Embedder Integration Is Rebuilt (step 14), so P2. Design unchanged (Q12). Need verified against Metabrowser at f5cc74682: /api/recent includes ignored files by default (include_ignored defaults to 1, server.py:3044), its projection carries gitignored_directories (python_inventory.py:2773), recent.py:47 sends them as gitignored_dirs, and the browser reads gitignored_dirs (app.js). Recorded on jlevy/fdu#223 at 48825b68.
