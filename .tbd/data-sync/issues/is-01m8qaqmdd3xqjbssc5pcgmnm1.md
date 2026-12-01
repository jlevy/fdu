---
type: is
id: is-01m8qaqmdd3xqjbssc5pcgmnm1
title: "prioritize: an optional depth, and a documented replace rule"
kind: task
status: open
priority: 3
version: 6
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T22:55:41.997Z
updated_at: 2026-12-01T02:11:38.871Z
started_at: 2026-11-30T23:34:23.583Z
---
Gap G37 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md; #215 F4 and plan point 9. prioritize accepts at most 64 paths, each call replaces the set, and it has no depth (opened.rs 37 and 312-317 at ffe42586), so a caller that chunks a long list keeps only its last chunk and a hint for one folder's first levels pulls its whole subtree ahead. Document the replace rule, and add an optional depth. Decided 2026-12-01 as Q22 (as recommended): document the replacement rule now (done in #230) and add an optional depth. Related: fdu-sgp7, fdu-1mwt.

## Notes

Documentation half done in PR #230: each prioritize call replaces the priority set (at most MAX_PRIORITY_PATHS = 64), an empty call clears it, documented on Rust OpenedIndex::prioritize, Python OpenedIndex.prioritize, and the engine architecture; the frontier reference-model test already guards the rule. Left open: the optional per-path depth (Q22 recommends adding it).
