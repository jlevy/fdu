---
type: is
id: is-01mb4m7q9jpsppn1zf9n6qmrfe
title: "Decision 2: Candidate bounds MAX_LOOKUP_PATHS=1,024 and 256 per structured Impact category"
kind: task
status: in_progress
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels:
  - decision
dependencies:
  - type: blocks
    target: is-01m8qaqd90a6gza2c6tb22j3n1
  - type: blocks
    target: is-01m8qaqdmxyy08rsvxgw9vjqx7
parent_id: is-01mb3te8a43jges9pka9xg3wae
review: pending
review_changed_at: 2026-12-30T23:23:21.403Z
created_at: 2026-12-30T23:23:17.681Z
updated_at: 2026-12-30T23:23:46.266Z
started_at: 2026-12-30T23:23:21.403Z
---
Question: What are the exact exported bounds for LookupMany and the three structured Impact categories (removed_subtrees, changed_paths, ancestor_paths)?

Options:
A (Recommended / Tentative): Start with MAX_LOOKUP_PATHS = 1,024 and 256 per structured Impact category (removed_subtrees, changed_paths, ancestor_paths) as test candidates. Prove fit, retained byte costs, overflow behavior, and max_reread_paths <= MAX_LOOKUP_PATHS under checkout/install churn before freezing.
B: Higher bounds (e.g., 4,096 / 1,024) with higher retained journal memory.

Tentative answer (under project policy decisions: tentative): Option A, verified by invariant (MAX_CHANGED_PATHS + MAX_ANCESTOR_PATHS <= MAX_LOOKUP_PATHS) and churn measurements before tagging 0.9.0.

Accountable decider for final sign-off: Maintainer (jlevy).
