---
type: is
id: is-01m8qaqdmxyy08rsvxgw9vjqx7
title: Exact changed paths beside ancestor impact; a removal named by its root (decision 9)
kind: task
status: open
priority: 2
version: 6
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: null
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T22:55:35.069Z
updated_at: 2026-12-30T15:53:50.615Z
started_at: 2026-12-01T02:02:31.240Z
---
Gaps G2 and G4 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md; #215 F7 remainder and decision 9. Decided 2026-11-30 as Q4 (as recommended). MAX_DIRTY_PATHS = 256 counts ancestors toward the cap (engine_contract.rs 1696, index.rs 7198-7219 at ffe42586), so removing or renaming about 250 entries, or a .gitignore edit reclassifying them, is one all-dirty commit (probe P3). Design: exact changed paths separate from ancestor paths, each bounded; a removed or renamed subtree named by its root in its own bounded field; merged batches a plain union. A kind change (file to directory or symlink) needs no field of its own: the path is in the impact and its Lookup answers the new kind (G4, folded here). Extends Impact after the public-types step (fdu-o7xt), and item 6's impact detail (fdu-bxrr).

## Notes

2026-12-30 (#516 Track A 3.3, Q4): Unblocked (fdu-o7xt / #242 marked Impact #[non_exhaustive] in 0.7.0). Verified on v0.8.1: Impact mixes exact changed paths and ancestors into dirty_paths capped at MAX_DIRTY_PATHS = 256 (index.rs:insert_dirty_ancestors). Add independently bounded changed_paths, ancestor_paths, and removed_subtrees with clean union merges and overflow fallback to all_dirty.
