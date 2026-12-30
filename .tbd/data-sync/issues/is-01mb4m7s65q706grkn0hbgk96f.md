---
type: is
id: is-01mb4m7s65q706grkn0hbgk96f
title: "Decision 6: Ship Python borrowed binary writable graph sink (write_graph_to) first; defer text sinks and threaded iterators"
kind: task
status: in_progress
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
labels:
  - decision
dependencies:
  - type: blocks
    target: is-01mb3terkre1q5k66zt319xz38
parent_id: is-01mb3te8a43jges9pka9xg3wae
review: pending
review_changed_at: 2026-12-30T23:23:21.404Z
created_at: 2026-12-30T23:23:19.620Z
updated_at: 2026-12-30T23:23:49.460Z
started_at: 2026-12-30T23:23:21.404Z
---
Question: Which Python graph streaming interface should B.3 ship first?

Options:
A (Recommended / Tentative): Ship one borrowed binary writable sink (PreparedGraph.write_graph_to and write_metadata_to) returning GraphExportReport with defined short/zero write, exception, flush, backpressure, and lock-free callback semantics (Review A21). Defer text sinks and threaded line iterators until a caller demonstrates need.
B: Ship binary sink, text sink, and background-thread line iterator together.

Tentative answer (under project policy decisions: tentative): Option A. Keeps lifetime, cancellation, and GIL boundaries simple and leak-free.

Accountable decider for final sign-off: Maintainer (jlevy).
