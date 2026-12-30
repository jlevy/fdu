---
type: is
id: is-01mb4jd7jgffgxa4q5vp7qh57n
title: "Scan-free machine-readable CLI capability descriptor (fdu --capabilities; #516 B.5, PR #519 A22)"
kind: feature
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels:
  - cli
dependencies: []
parent_id: is-01mb3te8a43jges9pka9xg3wae
created_at: 2026-12-30T22:51:21.039Z
updated_at: 2026-12-30T22:51:21.039Z
---
From PR #519 Review A (A22): add a small scan-free machine-readable capability response on the CLI (e.g., fdu --capabilities --format json) generated from the same fdu-core declarations as Python contract(), reporting supported schema versions, graph projections, ignore modes, dialects, limits, and compiled build features (watch, structure) so independent CLI consumers discover capabilities without version-floor guessing or error-probing.
