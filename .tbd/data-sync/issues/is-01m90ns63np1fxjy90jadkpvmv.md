---
type: is
id: is-01m90ns63np1fxjy90jadkpvmv
title: Prove deterministic extractor ownership and bounded admission
kind: task
status: closed
priority: 2
version: 5
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m8wjvyxfnwayh1p1jqyha5pv
hold: null
hold_until: null
review: null
created_at: 2026-12-04T14:01:57.108Z
updated_at: 2026-12-04T15:00:01.374Z
started_at: 2026-12-04T14:05:41.997Z
closed_at: 2026-12-04T15:00:01.373Z
close_reason: "Draft #334 3867216b passed independent follow-up and hosted checks for the 14-test ownership prototype. Retained producer byte bounds and production admission remain separate."
resolution: null
duplicate_of: null
---
Build a test-only qualification of per-dialect declaration ownership and per-relationship producer ownership. Reject duplicate or foreign claims and records before tallying, distinguish reinstating one warm producer result from appending, and keep capped records in stable source order under shuffled completion. Prove invalidation follows declared input identities while unrelated line/word evidence stays available. Keep the production wire and backend selection separate.

## Notes

Local proof ready at 185e65e14c475200292aa1fd3c3d3c5bda315e50 above fd70b189 in the isolated structure-producer-ownership branch. Nine targeted no-default tests and strict Clippy passed, plus fmt, module-name, atomic-write and whitespace checks. The test-only registry uses existing analyzer identity/provenance types, validates claims before source callbacks, and atomically refuses invalid results. All six owner completions and both record orders preserve exact counts while choosing the same source-ranked capped payload. Per-owner staging and lazy duplicate tracking have explicit record-count bounds, warm replay replaces one result, and declared dependencies drive scoped invalidation. A real words/line content-cache reopen has zero analysis candidates and one hit after graph identity changes. Unique validation is retained under structure-producer-ownership in the overnight evidence directory. Keep open for independent review and hosted CI. Production registry/wire/coverage, actual parser integration, pending declaration recognition, byte budgets and graph memory/throughput remain separate qualification.

Review fixes A1–A3 are ready at 3867216bfa130e061f6844a65b891df431121288 on draft #334. All 14 targeted tests and strict no-default Clippy passed, with fmt and whitespace checks. Effective dialect claims now bind cached totals and payload; unsupported dialects are unavailable; core admission limits are checked separately from projection caps. Re-extracted warm results match cold, while unchanged dialect and line/word records remain reusable. Detailed receipt is review-fix-3867216b.json in the ownership evidence directory. Keep open for independent follow-up and hosted CI.
