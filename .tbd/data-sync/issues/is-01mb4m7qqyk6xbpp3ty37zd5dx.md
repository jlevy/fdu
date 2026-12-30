---
type: is
id: is-01mb4m7qqyk6xbpp3ty37zd5dx
title: "Decision 3: Retire Impact::dirty_paths at 0.9.0 in favor of authoritative structured Impact"
kind: task
status: in_progress
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels:
  - decision
dependencies:
  - type: blocks
    target: is-01m8qaqdmxyy08rsvxgw9vjqx7
parent_id: is-01mb3te8a43jges9pka9xg3wae
review: pending
review_changed_at: 2026-12-30T23:23:21.403Z
created_at: 2026-12-30T23:23:18.141Z
updated_at: 2026-12-30T23:23:46.272Z
started_at: 2026-12-30T23:23:21.403Z
---
Question: Should Impact::dirty_paths be removed at the coordinated 0.9.0 breaking boundary, or retained alongside structured fields?

Options:
A (Recommended / Tentative): Retire Impact::dirty_paths at 0.9.0 (Review A10). If a temporary compatibility helper is provided, expose it only as an explicit conservative conversion that escalates to all_dirty whenever combined entries exceed 256 or removed_subtrees is non-empty.
B: Keep both dirty_paths and structured fields populated simultaneously.

Tentative answer (under project policy decisions: tentative): Option A. Keeping dirty_paths populated causes silent divergence when a 500-file removal collapses to 1 removed_subtrees entry.

Accountable decider for final sign-off: Maintainer (jlevy).
