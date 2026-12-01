---
type: is
id: is-01m8qaqd90a6gza2c6tb22j3n1
title: One Lookup reads many paths
kind: task
status: open
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: null
labels: []
dependencies:
  - type: blocks
    target: is-01m8qaqe1xz4h52p7b74bf5fq8
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T22:55:34.688Z
updated_at: 2026-12-01T23:13:45.061Z
started_at: 2026-12-01T02:02:31.270Z
---
Gap G1 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md; #215 F5. A follower rereads every dirty path, but a read holds at most MAX_READ_PROJECTIONS = 16 projections and Lookup takes one path (engine_contract.rs 769 and 943 at ffe42586), so a 17-path reread fails (probe P4) and larger rereads split across versions. Lookup takes a list of paths (bounded near 1,024, charged per path, three-valued per path), in Rust and fdu.opened. Verified: equals one Lookup per path at the same version; the bound and refusal are typed.

## Notes

2026-12-01 (#242 review A2): Lookup's single path field can't become a list additively. G1's batched lookup is a new ReadProjection variant (e.g. LookupMany) with its own ProjectionResult variant; #242 marks both enums #[non_exhaustive] so adding them is not a break. Single-path Lookup is unchanged.
