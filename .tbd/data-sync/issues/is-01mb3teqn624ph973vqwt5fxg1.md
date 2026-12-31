---
type: is
id: is-01mb3teqn624ph973vqwt5fxg1
title: Per-unit ContentUnit::Structure sidecar caching for warm graph extraction (#516 B.2)
kind: feature
status: in_progress
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: antigravity-7b791e1d@spud10
labels:
  - structure
  - cache
dependencies: []
parent_id: is-01mb3te8a43jges9pka9xg3wae
hold: null
hold_until: null
created_at: 2026-12-30T15:52:44.452Z
updated_at: 2026-12-31T18:11:49.822Z
started_at: 2026-12-31T15:47:17.849Z
---
GitHub #516 B.2. In v0.8.1, ContentUnit supports Lines, Code, and Words only, so every write_graph() call re-reads and re-parses every source file from disk. Add ContentUnit::Structure (label 'structure', additive on #[non_exhaustive] ContentUnit and ContentUnit::ALL) and persist per-file FileStructure records in <key>.structure.analysis.bin reusing 0.8.0's per-unit sidecar layout (fdu.cache/4). Key records by relative path, Fingerprint, extractor (id, version), and per-file ExtractionLimits (keeping cumulative run caps at emission time) so warm runs only reparse modified files without touching lines/code/words sidecars.

## Notes

2026-12-30 (#516 B.2; PR #519 Review A, A19 & A20): Cache deterministic per-file facts only (initially built-ins or explicitly cacheable extractors). Key by full native identity, full Fingerprint (INCLUDING dev, inode, size, mtime, ctime), dialect, relevant registry/detection semantics, producer (id, version), and per-file policy; preserve verified-read check on cache hits; exclude transient errors and run-level truncation. Bound nested counts, string lengths, and decoded bytes BEFORE allocating; validate spans/refs; safe filtered merge preserving unrelated valid records; late save/join on cancel; private storage and clearing; measure before enabling by default.

2026-12-31 (Stack #521 Layer 6): Implemented ContentUnit::Structure (<key>.structure.analysis.bin, fdu.cache/4), StructureExtractor::is_cacheable, verify_source_identity on hits, graph_structure_cache pre-allocation bounds + safe filtered merge + owner-only 0600 atomic save, opt-in GraphExportOptions::with_structure_cache / Python use_structure_cache, and exhaustive tests on branch feat/roadmap-6-graph-cache-and-stream, PR #526, commit 356b05442. Passed local make check + make cross-lint (all 5 targets); awaiting PR #526 CI and merge before closing.
