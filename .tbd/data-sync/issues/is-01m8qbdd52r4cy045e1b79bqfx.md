---
type: is
id: is-01m8qbdd52r4cy045e1b79bqfx
title: "Metabrowser treemap path: rollup projection at an opened root"
kind: task
status: open
priority: 3
version: 1
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
labels:
  - structure
dependencies: []
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
created_at: 2026-11-30T23:07:35.456Z
updated_at: 2026-11-30T23:07:35.456Z
---
PR #229 review A1 and A8. Metabrowser consumes fdu through PyO3 and an opened handle and lists parsing fdu reports as a non-goal (its provider plan, mb-hej8). An opened root runs no analyzers (crates/fdu-core/src/opened.rs basis), so neither a new --format nor code-line metrics reach its treemap. Design, with Metabrowser's plan open: a native rollup projection at an opened root with populations and additive measures, a heaviest-first node budget with an exact remainder (fdu's tree --limit is a pre-order cut, not this bound), and, for code-line sizing, either a content tier at an opened root (re-analysis on verified change through apply_analysis) or a decision that code-sized maps are a batch answer there.
