---
type: is
id: is-01mb4m7pswhw1k75bbcvdw8292
title: "Decision 1: Carry one effective (size, time) pair on Filter, inherited by report display and sorting"
kind: task
status: in_progress
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels:
  - decision
dependencies:
  - type: blocks
    target: is-01m8q21catxk6sbceg9wr1hetq
parent_id: is-01mb3te8a43jges9pka9xg3wae
review: pending
review_changed_at: 2026-12-30T23:23:21.400Z
created_at: 2026-12-30T23:23:17.178Z
updated_at: 2026-12-30T23:23:42.853Z
started_at: 2026-12-30T23:23:21.399Z
---
Question: Should SizeMetric and TimeBasis live once on Filter and be inherited by Report display/sorting, or should Selection allow independent display overrides?

Options:
A (Recommended / Tentative): Carry one effective (size, time) pair on Filter, inherited by report display and sorting. Do not add independent display overrides unless a caller demonstrates a need.
B: Keep separate size/time fields on Selection and Filter.

Tentative answer (under project policy decisions: tentative): Option A. Avoids dual-clock confusion where a report filters by one clock/metric and sorts/displays another.

Accountable decider for final sign-off: Maintainer (jlevy).
