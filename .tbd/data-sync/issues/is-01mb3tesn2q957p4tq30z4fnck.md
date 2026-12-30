---
type: is
id: is-01mb3tesn2q957p4tq30z4fnck
title: Per-section report schema compatibility metadata and machine-output change table (#251)
kind: feature
status: open
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels: []
dependencies:
  - type: blocks
    target: is-01mb4m7t5z1a3q1vs3157h3z17
  - type: blocks
    target: is-01mb4jd7jgffgxa4q5vp7qh57n
parent_id: is-01mb3te8a43jges9pka9xg3wae
created_at: 2026-12-30T15:52:46.497Z
updated_at: 2026-12-30T23:23:48.714Z
---
GitHub #251, batched with #516 Phase 2's fdu.report/15 bump. Add an additive section_versions map to the report JSON/YAML envelope and JSONL header record so strict consumers can verify compatibility per section instead of breaking on every whole-report schema bump when their consumed sections did not change. Add a section-delta compatibility table to docs/machine-output.md and update fdu --skill validation guidance.

## Notes

2026-12-30 (#251; PR #519 Review A, A13): Enforce reader-first rollout order so fdu.report/15 writer never breaks strict CLI consumers (like Metabrowser's Code plugin, which validates fdu.report/14 verbatim). Publish /15 + section_versions fixtures and migrate strict readers first (supporting strict /14 and /15+ section-version checks across envelope, consumed sections, status, coverage, bounds, units, and nested row dependencies) before shipping the 0.9.0 writer.
