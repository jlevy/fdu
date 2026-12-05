---
type: is
id: is-01m92d4xxs3a0pcrzz5f5j0qdq
title: Bound verified source reads during concurrent growth
kind: bug
status: closed
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m92b5wm1amhnh7vq3n33vfaw
hold: null
hold_until: null
review: null
created_at: 2026-12-05T06:09:33.625Z
updated_at: 2026-12-05T07:37:52.680Z
started_at: 2026-12-05T06:10:25.108Z
closed_at: 2026-12-05T07:37:52.679Z
close_reason: "PR #423 bounds explicit verified source reads to the discovered size plus one EOF probe. Astra follow-up found the bounds resolved, and exact caf9598073df hosted checks passed (23 success, 2 skipped). Product provider packaging remains tracked in fdu-ovdc."
resolution: null
duplicate_of: null
---
Track PR #423 Astra review A1. Bound explicit capture to the verified size plus one EOF probe and refuse a growing source immediately. Preserve the ordinary analysis path and demonstrate the bound with a controlled reader.

## Notes

Draft #423 contains one-byte EOF probe and deterministic concurrent-growth regression. Earlier exact native run 47487720568 archive 15919991003 confirms the real Ruff provider fixture. Latest 73b71a3b passed the seven local preparation tests, capture suite with 40 passed and seven optional skips, and standard all-build-feature Clippy. Waiting on latest CI and independent follow-up.
