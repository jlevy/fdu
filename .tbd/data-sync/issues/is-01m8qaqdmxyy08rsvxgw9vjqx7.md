---
type: is
id: is-01m8qaqdmxyy08rsvxgw9vjqx7
title: Exact changed paths beside ancestor impact; a removal named by its root (decision 9)
kind: task
status: in_progress
priority: 2
version: 11
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: antigravity-7b791e1d@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01m8q1wcgh39kq8wsnd9c821sk
  - type: blocks
    target: is-01mb4m7t5z1a3q1vs3157h3z17
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T22:55:35.069Z
updated_at: 2026-12-31T08:57:39.957Z
started_at: 2026-12-01T02:02:31.240Z
---
Gaps G2 and G4 in docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md; #215 F7 remainder and decision 9. Decided 2026-11-30 as Q4 (as recommended). MAX_DIRTY_PATHS = 256 counts ancestors toward the cap (engine_contract.rs 1696, index.rs 7198-7219 at ffe42586), so removing or renaming about 250 entries, or a .gitignore edit reclassifying them, is one all-dirty commit (probe P3). Design: exact changed paths separate from ancestor paths, each bounded; a removed or renamed subtree named by its root in its own bounded field; merged batches a plain union. A kind change (file to directory or symlink) needs no field of its own: the path is in the impact and its Lookup answers the new kind (G4, folded here). Extends Impact after the public-types step (fdu-o7xt), and item 6's impact detail (fdu-bxrr).

## Notes

2026-12-30 (#516 3.3, Q4; PR #519 Review A, A9 & A10): Make structured Impact (changed_paths, ancestor_paths, removed_subtrees) authoritative at 0.9.0 and retire dirty_paths (or expose only an explicit conservative conversion escalating to all_dirty when combined > 256 or removed_subtrees non-empty). Define removed_subtrees as an ordered prefix tombstone applied before surviving upserts; collapse removals at source before overflow; distinguish exact changed_paths (where non-file upserts evict prior file entries) from aggregate-only ancestor_paths; prove max reread set <= MAX_LOOKUP_PATHS.

2026-12-31 (Stack #521 Layer 3): Implemented on branch feat/roadmap-3-live-paging-and-changes, PR #523, commit b27a4a9d7. Passed local make check + make cross-lint; awaiting PR #523 CI and merge before closing.
