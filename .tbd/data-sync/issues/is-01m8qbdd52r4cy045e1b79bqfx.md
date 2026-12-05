---
type: is
id: is-01m8qbdd52r4cy045e1b79bqfx
title: "Metabrowser treemap path: rollup projection at an opened root"
kind: task
status: in_progress
priority: 3
version: 4
spec_path: docs/project/research/research-2026-11-30-code-structure-and-semantic-indexes.md
delegate: claude-code@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
hold: null
hold_until: null
created_at: 2026-11-30T23:07:35.456Z
updated_at: 2026-12-05T22:56:35.589Z
started_at: 2026-12-05T22:56:32.198Z
---
PR #229 review A1 and A8. Metabrowser consumes fdu through PyO3 and an opened handle and lists parsing fdu reports as a non-goal (its provider plan, mb-hej8). An opened root runs no analyzers (crates/fdu-core/src/opened.rs basis), so neither a new --format nor code-line metrics reach its treemap. Design, with Metabrowser's plan open: a native rollup projection at an opened root with populations and additive measures, a heaviest-first node budget with an exact remainder (fdu's tree --limit is a pre-order cut, not this bound), and, for code-line sizing, either a content tier at an opened root (re-analysis on verified change through apply_analysis) or a decision that code-sized maps are a batch answer there.

Code structure plan (docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md): this bead also carries paged reads of the graph view at an opened root, since page continuations belong to an opened root and an opened root runs no analyzers; the plan's graph has no pages. The graph implies no analysis, so its metadata form is the heaviest-first, node-budgeted tree described here, and the treemap half of this bead needs that node bound at an opened root rather than content analysis there; code-sized maps and entities need the content tier. Plan open question 8 asks whether Metabrowser reaches the graph through this bead or through a change to its provider plan (mb-hej8).

## Notes

Verified Metabrowser #1009 merged ba1e13d0. Live main 64f7afb8 registers only Python. Active plan-2026-12-01-swappable-inventory-backend-on-fdu.md requires one qualifying FDU release for Phase 1; v0.7.0 includes #242/#245 but many opened-root prerequisites remain open, including pinned reads, position resumption and rollup completeness. Node budget fdu-g27f is downstream Phase 2. Draft handoff in ext3 agent-evidence/metabrowser-handoff/handoff-draft.md distinguishes FDU #451 installed batch graph proof from the opened-root contract. No provider change or upstream post.
