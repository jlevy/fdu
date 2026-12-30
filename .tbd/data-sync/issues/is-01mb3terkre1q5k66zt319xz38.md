---
type: is
id: is-01mb3terkre1q5k66zt319xz38
title: Streaming and in-memory fdu.graph/1 consumption in Python (#516 B.3)
kind: feature
status: open
priority: 3
version: 1
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels:
  - structure
  - python
dependencies: []
parent_id: is-01mb3te8a43jges9pka9xg3wae
created_at: 2026-12-30T15:52:45.431Z
updated_at: 2026-12-30T15:52:45.431Z
---
GitHub #516 B.3. In v0.8.1, PreparedGraph.write_graph(destination, ...) publishes only to a new filesystem path on a hard-link-capable parent directory. Add PreparedGraph.write_graph_to(stream, ...) (and write_metadata_to, plus iter_graph_jsonl if confirmed in review) releasing the GIL during Rust extraction/formatting and flushing bounded chunks to a caller-supplied Python writable stream so in-process tools avoid temp-file round-trips.
