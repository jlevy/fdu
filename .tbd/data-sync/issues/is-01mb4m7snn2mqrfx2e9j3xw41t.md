---
type: is
id: is-01mb4m7snn2mqrfx2e9j3xw41t
title: "Decision 7: Use 0-based first effectively ignored component depth for ignored_from, explicitly distinguishing unknown"
kind: task
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels:
  - decision
dependencies:
  - type: blocks
    target: is-01m8qaqfs1cr6j3t4k0c3ysbba
parent_id: is-01mb3te8a43jges9pka9xg3wae
review: pending
review_changed_at: 2026-12-30T23:23:21.404Z
created_at: 2026-12-30T23:23:20.116Z
updated_at: 2026-12-30T23:23:44.464Z
started_at: 2026-12-30T23:23:21.404Z
---
Question: What exact index basis and unknown-state representation should ignored_from use?

Options:
A (Recommended / Tentative): 0-based index of the first effectively ignored component (including the entry itself when matched directly, so portable_path.split('/')[..=d] names the governing path). Explicitly distinguish unrequested, unknown (controls disabled or ancestor .gitignore unreadable/refused), known-unignored, and ignored depth. Keep rule-file and line provenance separate.
B: 1-based depth or omit the entry itself when directly matched.

Tentative answer (under project policy decisions: tentative): Option A. Unambiguous slice indexing on PortablePath with zero ambiguity between unknown and unignored.

Accountable decider for final sign-off: Maintainer (jlevy).
