---
type: is
id: is-01mb4m7r65qmfs391cd8as9xs1
title: "Decision 4: Pair fdu.report/15 with #251 section_versions reader-first; keep Q11 default tree symlinks in Track C"
kind: task
status: in_progress
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels:
  - decision
dependencies:
  - type: blocks
    target: is-01m8q21fyhp8nptgj2v17mj6v1
  - type: blocks
    target: is-01mb3tesn2q957p4tq30z4fnck
parent_id: is-01mb3te8a43jges9pka9xg3wae
review: pending
review_changed_at: 2026-12-30T23:23:21.404Z
created_at: 2026-12-30T23:23:18.596Z
updated_at: 2026-12-30T23:23:45.025Z
started_at: 2026-12-30T23:23:21.404Z
---
Question: Should fdu.report/15 bundle #251 section_versions under a reader-first migration order, and should Q11 default tree symlink listing stay out of 0.9.0?

Options:
A (Recommended / Tentative): Pair fdu.report/15 with #251 section_versions and migrate strict readers first (Review A13). Keep explicit Filter::kinds symlink listing (U3 strict) in 0.9.0; defer Q11 default tree symlink inclusion to a separately documented compatibility decision in Track C.
B: Bump fdu.report/15 without section_versions or include Q11 default tree symlinks in 0.9.0.

Tentative answer (under project policy decisions: tentative): Option A. Prevents breaking live CLI consumers on writer rollout and isolates default tree output compatibility.

Accountable decider for final sign-off: Maintainer (jlevy).
