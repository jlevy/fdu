---
type: is
id: is-01m8qaqd90a6gza2c6tb22j3n1
title: One Lookup reads many paths
kind: task
status: in_progress
priority: 2
version: 11
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: antigravity-7b791e1d@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01m8qaqe1xz4h52p7b74bf5fq8
  - type: blocks
    target: is-01m8qaqdmxyy08rsvxgw9vjqx7
  - type: blocks
    target: is-01mb4m7t5z1a3q1vs3157h3z17
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T22:55:34.688Z
updated_at: 2026-12-31T08:57:38.987Z
started_at: 2026-12-01T02:02:31.270Z
---
Gap G1 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md; #215 F5. A follower rereads every dirty path, but a read holds at most MAX_READ_PROJECTIONS = 16 projections and Lookup takes one path (engine_contract.rs 769 and 943 at ffe42586), so a 17-path reread fails (probe P4) and larger rereads split across versions. Lookup takes a list of paths (bounded near 1,024, charged per path, three-valued per path), in Rust and fdu.opened. Verified: equals one Lookup per path at the same version; the bound and refusal are typed.

## Notes

2026-12-30 (#516 Track A 3.1): Unblocked (fdu-o7xt / #242 shipped #[non_exhaustive] ReadProjection, ProjectionResult, Error::is_request_bound, and #231 exported bounds in fdu.opened in 0.7.0). Verified on v0.8.1: only single-path Lookup exists under MAX_READ_PROJECTIONS = 16. Add additive ReadProjection::LookupMany, ProjectionResult::LookupMany, Error::LookupPathLimit, and exported MAX_LOOKUP_PATHS = 1_024 across Rust and Python.

2026-12-31 (Stack #521 Layer 3): Implemented on branch feat/roadmap-3-live-paging-and-changes, PR #523, commit b27a4a9d7. Passed local make check + make cross-lint; awaiting PR #523 CI and merge before closing.
