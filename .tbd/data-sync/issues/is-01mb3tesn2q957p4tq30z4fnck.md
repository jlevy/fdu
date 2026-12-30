---
type: is
id: is-01mb3tesn2q957p4tq30z4fnck
title: Per-section report schema compatibility metadata and machine-output change table (#251)
kind: feature
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels: []
dependencies: []
parent_id: is-01mb3te8a43jges9pka9xg3wae
created_at: 2026-12-30T15:52:46.497Z
updated_at: 2026-12-30T15:52:46.497Z
---
GitHub #251, batched with #516 Phase 2's fdu.report/15 bump. Add an additive section_versions map to the report JSON/YAML envelope and JSONL header record so strict consumers can verify compatibility per section instead of breaking on every whole-report schema bump when their consumed sections did not change. Add a section-delta compatibility table to docs/machine-output.md and update fdu --skill validation guidance.
