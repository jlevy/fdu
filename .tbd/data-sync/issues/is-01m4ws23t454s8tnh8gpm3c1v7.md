---
type: is
id: is-01m4ws23t454s8tnh8gpm3c1v7
title: Measure and reduce full-index copying in query-bound watch reports
kind: task
status: closed
priority: 2
version: 4
delegate: claude-code@spud10
labels: []
dependencies: []
hold: null
hold_until: null
review: null
created_at: 2026-10-14T08:39:30.365Z
updated_at: 2026-12-23T18:34:09.616Z
started_at: 2026-10-14T16:18:24.125Z
closed_at: 2026-12-23T18:34:09.616Z
close_reason: "PR #503 (e423147cc, 21/21 CI green): H223 watch_session::Session::report projects directly under index.read_with without cloning Index, with lock-released Volumes parity test"
resolution: null
duplicate_of: null
---
Copy audit for PR205: Index.watch clones native Index into independent IndexHandle; Session.report calls IndexHandle.snapshot (Index.clone) before projection, even for small reports. persist_due may snapshot for safe persistence. Measure startup, repeated report, and persistence clone time/RSS against OpenedIndex observe/read. Reduce avoidable full-index clones through coherent native projection or shared immutable ownership where justified, preserving independent watcher lifecycle, report snapshot identity, concurrency/lock ordering, and stable persistence semantics. Do not describe retaining a Rust handle as eliminating all native copies.

## Notes

Terminology review: Index is a current batch API, not deprecated. Index.watch creates an independent query-bound session; the same core Session also serves CLI watch mode. Preserve these current semantics when reducing copies. OpenedIndex is not a drop-in replacement for query selection, cache and persistence policy, or independent session ownership. Do not retain redundant internals solely for hypothetical backward compatibility.
