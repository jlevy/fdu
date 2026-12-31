---
type: is
id: is-01mb3terkre1q5k66zt319xz38
title: Streaming and in-memory fdu.graph/1 consumption in Python (#516 B.3)
kind: feature
status: in_progress
priority: 3
version: 4
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: antigravity-7b791e1d@spud10
labels:
  - structure
  - python
dependencies: []
parent_id: is-01mb3te8a43jges9pka9xg3wae
hold: null
hold_until: null
created_at: 2026-12-30T15:52:45.431Z
updated_at: 2026-12-31T18:11:50.444Z
started_at: 2026-12-31T15:47:18.272Z
---
GitHub #516 B.3. In v0.8.1, PreparedGraph.write_graph(destination, ...) publishes only to a new filesystem path on a hard-link-capable parent directory. Add PreparedGraph.write_graph_to(stream, ...) (and write_metadata_to, plus iter_graph_jsonl if confirmed in review) releasing the GIL during Rust extraction/formatting and flushing bounded chunks to a caller-supplied Python writable stream so in-process tools avoid temp-file round-trips.

## Notes

2026-12-30 (#516 B.3; PR #519 Review A, A21): Narrow initial scope to borrowed binary writable sink (PreparedGraph.write_graph_to(binary_writable, ...) returning GraphExportReport matching file output). Specify short/zero writes, exceptions, flushing, ownership, backpressure, worker cleanup, and callbacks outside engine locks. Defer text sinks (incremental UTF-8) and threaded iterators (cancellation + drop join) until a caller needs them.

2026-12-31 (Stack #521 Layer 6): Implemented PreparedGraph.write_graph_to and write_metadata_to with 64 KiB bounded PyBinarySink, off-GIL extraction/formatting, short/zero-write & exact exception propagation, flush & clean worker teardown, and full Python test suite on branch feat/roadmap-6-graph-cache-and-stream, PR #526, commit 356b05442. Passed local make check + make cross-lint; awaiting PR #526 CI and merge before closing.
