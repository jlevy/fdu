---
type: is
id: is-01mb4m7rmz5wrv3216e5nrg2v7
title: "Decision 5: Deliver B.1 graph filtering on shared Filter and negotiated fdu.graph/2 in 0.9.0"
kind: task
status: in_progress
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels:
  - decision
dependencies:
  - type: blocks
    target: is-01mb3tep705k2f8z05mzaed60q
parent_id: is-01mb3te8a43jges9pka9xg3wae
review: pending
review_changed_at: 2026-12-30T23:23:21.404Z
created_at: 2026-12-30T23:23:19.069Z
updated_at: 2026-12-30T23:23:48.355Z
started_at: 2026-12-30T23:23:21.404Z
---
Question: Should B.1 graph filtering ship on shared Filter with negotiated fdu.graph/2 in 0.9.0 (keeping unfiltered fdu.graph/1 unchanged), or ship an interim 0.8.x patch?

Options:
A (Recommended / Tentative): Deliver B.1 early in 0.9.0 on the shared Filter and negotiated fdu.graph/2 contract while keeping unfiltered fdu.graph/1 byte-compatible for existing readers (Review A14, A15).
B: Mutate fdu.graph/1 in place or ship a separate temporary CLI flag in 0.8.x.

Tentative answer (under project policy decisions: tentative): Option A. Avoids silent schema mutation on fdu.graph/1 and ensures one Filter model across all surfaces.

Accountable decider for final sign-off: Maintainer (jlevy).
