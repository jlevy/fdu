---
type: is
id: is-01m8pvv98qtse81qex61mre9b8
title: Performance improvements for every caller found integrating the opened root into an embedder
kind: epic
status: in_progress
priority: 2
version: 6
labels:
  - performance
dependencies: []
child_order_hints:
  - is-01m8pvvkpcmv72xkkja1m60byf
  - is-01m8pvvmsg2pb2yg4nnvsej53y
  - is-01m8pvvp6kybrkvakrxszqn3nh
  - is-01m8pvvqn2brb4dx6y0n62c0ee
created_at: 2026-11-30T18:35:33.015Z
updated_at: 2026-11-30T18:35:54.742Z
---
Strict improvements in speed or simplicity for every fdu caller, found by measuring the opened root under an embedder (a 51k- and 301k-entry synthetic tree, Rust probe, callgrind, allocation counts). Each layer keeps every answer and Work counter identical and lands as one draft PR on the embedder stack. Layers: select before materializing (A1), allocation-free name classification (A2), Python rows without the dict round trip (A8), selected Report walks (A7). Planned follow-ups, out of scope here: unread serving indexes (A3), one shared string per name and path (A4), slot diet (A5), fitting the arena at completion (A6), bounded journal polls (A9), arena-packed entries (B1), allocator choice (B2), and reads that walk while holding the index read guard.
