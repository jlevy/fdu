---
type: is
id: is-01mb3teqn624ph973vqwt5fxg1
title: Per-unit ContentUnit::Structure sidecar caching for warm graph extraction (#516 B.2)
kind: feature
status: deferred
priority: 3
version: 5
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
updated_at: 2027-01-02T03:41:58.053Z
started_at: 2026-12-31T15:47:17.849Z
---
GitHub #516 B.2. In v0.8.1, ContentUnit supports Lines, Code, and Words only, so every write_graph() call re-reads and re-parses every source file from disk. Add ContentUnit::Structure (label 'structure', additive on #[non_exhaustive] ContentUnit and ContentUnit::ALL) and persist per-file FileStructure records in <key>.structure.analysis.bin reusing 0.8.0's per-unit sidecar layout (fdu.cache/4). Key records by relative path, Fingerprint, extractor (id, version), and per-file ExtractionLimits (keeping cumulative run caps at emission time) so warm runs only reparse modified files without touching lines/code/words sidecars.

## Notes

2026-12-30 (#516 B.2; PR #519 Review A, A19 & A20): Cache deterministic per-file facts only (initially built-ins or explicitly cacheable extractors). Key by full native identity, full Fingerprint (INCLUDING dev, inode, size, mtime, ctime), dialect, relevant registry/detection semantics, producer (id, version), and per-file policy; preserve verified-read check on cache hits; exclude transient errors and run-level truncation. Bound nested counts, string lengths, and decoded bytes BEFORE allocating; validate spans/refs; safe filtered merge preserving unrelated valid records; late save/join on cancel; private storage and clearing; measure before enabling by default.

2027-01-01 (Decision 1A — Deferred to 0.9.x, PR #526 closed/deferred): Deferred out of the 0.9.0 stack pending paired warm-vs-cold wall-time and peak-RSS benchmarks on 50k-300k repos proving binary decoding + verified-read open/fstat + save_merged beats parallel pure-Rust extraction. Preconditions from PR #526 Reviews A & B (A1-A3, B1-B6) before re-introducing: (1) independent structure payload version inside content_cache.rs FORMAT_VERSION=9 (reported under fdu.cache/4); (2) enforce stored_state::content_tier_writable + snapshot-first publication coordinated with PreparedCapture PendingSave (never orphan sidecars on partial captures or resurrect cleared caches or wipe newer captures); (3) prune deleted files on zero-miss warm exports; (4) pre-encode validation (skip single uncacheable record without wiping root sidecar, reject duplicate keys / empty producer_id / transient OOM, never truncate error reasons); (5) strict AnalysisSet::has_metrics() separation so ContentUnit::Structure never leaks into analyze_index / metrics sidecars / Request::validate().
