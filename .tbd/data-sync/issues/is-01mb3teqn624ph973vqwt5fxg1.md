---
type: is
id: is-01mb3teqn624ph973vqwt5fxg1
title: Per-unit ContentUnit::Structure sidecar caching for warm graph extraction (#516 B.2)
kind: feature
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels:
  - structure
  - cache
dependencies: []
parent_id: is-01mb3te8a43jges9pka9xg3wae
created_at: 2026-12-30T15:52:44.452Z
updated_at: 2026-12-30T15:52:44.452Z
---
GitHub #516 B.2. In v0.8.1, ContentUnit supports Lines, Code, and Words only, so every write_graph() call re-reads and re-parses every source file from disk. Add ContentUnit::Structure (label 'structure', additive on #[non_exhaustive] ContentUnit and ContentUnit::ALL) and persist per-file FileStructure records in <key>.structure.analysis.bin reusing 0.8.0's per-unit sidecar layout (fdu.cache/4). Key records by relative path, Fingerprint, extractor (id, version), and per-file ExtractionLimits (keeping cumulative run caps at emission time) so warm runs only reparse modified files without touching lines/code/words sidecars.
