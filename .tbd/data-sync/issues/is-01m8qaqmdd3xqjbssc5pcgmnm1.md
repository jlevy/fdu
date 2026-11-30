---
type: is
id: is-01m8qaqmdd3xqjbssc5pcgmnm1
title: "prioritize: an optional depth, and a documented replace rule"
kind: task
status: open
priority: 3
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
created_at: 2026-11-30T22:55:41.997Z
updated_at: 2026-11-30T22:55:41.997Z
---
Gap G37 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md; #215 F4 and plan point 9. prioritize accepts at most 64 paths, each call replaces the set, and it has no depth (opened.rs 37 and 312-317 at ffe42586), so a caller that chunks a long list keeps only its last chunk and a hint for one folder's first levels pulls its whole subtree ahead. Document the replace rule, and add an optional depth. Minor design decision. Related: fdu-sgp7, fdu-1mwt.
