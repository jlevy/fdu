---
type: is
id: is-01m8qaqe1xz4h52p7b74bf5fq8
title: Lookup evaluates a selection for each path
kind: task
status: in_progress
priority: 3
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T22:55:35.485Z
updated_at: 2026-12-01T02:02:31.272Z
started_at: 2026-12-01T02:02:31.272Z
---
Gap G5 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md. A caller keeping a filtered view current from dirty paths must reimplement selection or rerun a full Flat scan per version, because Lookup takes no selection (engine_contract.rs 943 at ffe42586). On top of batched lookups (G1) and U1's selection model, Lookup accepts an optional selection and reports admitted per path. Verified: admitted equals membership in a Flat page under the same selection at the same version.
