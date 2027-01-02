---
type: is
id: is-01mb3terkre1q5k66zt319xz38
title: Streaming and in-memory fdu.graph/1 consumption in Python (#516 B.3)
kind: feature
status: in_progress
priority: 3
version: 5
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
updated_at: 2027-01-02T03:42:02.197Z
started_at: 2026-12-31T15:47:18.272Z
---
GitHub #516 B.3. In v0.8.1, PreparedGraph.write_graph(destination, ...) publishes only to a new filesystem path on a hard-link-capable parent directory. Add PreparedGraph.write_graph_to(stream, ...) (and write_metadata_to, plus iter_graph_jsonl if confirmed in review) releasing the GIL during Rust extraction/formatting and flushing bounded chunks to a caller-supplied Python writable stream so in-process tools avoid temp-file round-trips.

## Notes

2026-12-30 (#516 B.3; PR #519 Review A, A21): Narrow initial scope to borrowed binary writable sink (PreparedGraph.write_graph_to(binary_writable, ...) returning GraphExportReport matching file output).

2027-01-01 (Decision 1A — Folded into 0.9.0 Layer 5 / PR #525): Folded ~250 LOC PyBinarySink (write_graph_to / write_metadata_to) from deferred PR #526 into Layer 5 (PR #525) with Review A/B fixes A4 (GIL-held Py<PyAny> drop, overflow -> ValueError, narrow getattr to AttributeError), A6 (BinaryWritable Protocol), and B7 (bypass _call() for sink-setup exceptions).
