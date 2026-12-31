---
type: is
id: is-01m8qaqhvdnsdy3s3jpp1mw1t1
title: Subtree completeness in the roll-up
kind: task
status: in_progress
priority: 2
version: 11
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: antigravity-7b791e1d@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01mb3tesn2q957p4tq30z4fnck
  - type: blocks
    target: is-01mb4m7t5z1a3q1vs3157h3z17
  - type: blocks
    target: is-01m8q1t9chv65krez4d1w50hj8
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T22:55:39.373Z
updated_at: 2026-12-31T04:50:14.108Z
started_at: 2026-12-01T02:02:31.268Z
---
Gap G16 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md; #215 F6 second half. A directory's roll-up totals are lower bounds when a descendant could not be listed, and nothing says so: with a/locked unreadable, RollUp(a) reports 1 file and the Tree page says complete (probe P9). RollUpSummary has no completeness (index.rs 216-239 at ffe42586) and children_complete covers only a directory's own listing. Maintain a count of incomplete descendant directories in both roll-up partitions through the same ancestor merge as U8 (fdu-faqv), and show it on Lookup and Tree rows so a total states whether it is exact. Priced on the ancestor-merge path; held to a walk after every step by the reference model.

## Notes

Implemented on Layer 2 branch feat/roadmap-2-unified-filter (PR #522, commit 16138c0a2, GitHub Stack #521). Local make check and make cross-lint passed; awaiting CI 21/21 and PR merge before closing.
