---
type: is
id: is-01m8qaqhvdnsdy3s3jpp1mw1t1
title: Subtree completeness in the roll-up
kind: task
status: open
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: null
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T22:55:39.373Z
updated_at: 2026-12-30T15:53:48.486Z
started_at: 2026-12-01T02:02:31.268Z
---
Gap G16 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md; #215 F6 second half. A directory's roll-up totals are lower bounds when a descendant could not be listed, and nothing says so: with a/locked unreadable, RollUp(a) reports 1 file and the Tree page says complete (probe P9). RollUpSummary has no completeness (index.rs 216-239 at ffe42586) and children_complete covers only a directory's own listing. Maintain a count of incomplete descendant directories in both roll-up partitions through the same ancestor merge as U8 (fdu-faqv), and show it on Lookup and Tree rows so a total states whether it is exact. Priced on the ancestor-merge path; held to a walk after every step by the reference model.

## Notes

2026-12-30 (#516 Track A 2.3): Unblocked (fdu-o7xt / #242 shipped in 0.7.0). Verified on v0.8.1: RollUp and RollUpSummary carry no incomplete_dirs count. Maintain incomplete_dirs: u64 in both all and lazy unignored partitions through the ancestor merge alongside fdu-faqv, batched into fdu.report/15 with fdu-9pxh (#251).
