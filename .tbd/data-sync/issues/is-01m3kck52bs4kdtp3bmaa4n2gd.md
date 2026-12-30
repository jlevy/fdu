---
type: is
id: is-01m3kck52bs4kdtp3bmaa4n2gd
title: "watch: startup runs a ~37 s serial revalidation walk after a 7 s parallel cold scan"
kind: task
status: open
priority: 3
version: 5
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: null
labels: []
dependencies: []
parent_id: is-01m3k8bt8hecrgkpm85chp4qne
hold: null
hold_until: null
created_at: 2026-09-28T06:52:45.513Z
updated_at: 2026-12-30T15:54:42.594Z
started_at: 2026-12-01T02:10:36.223Z
---
Soak finding on a 476k-entry root: 60.5 s to the initial report = parallel cold scan ~7 s (21.5 CPU s) + snapshot save ~4 s + a serial revalidation walk ~37 s + rendering a 225 MB initial files view (RSS to 836 MB). Check whether the revalidation after a fresh cold scan is required by the observation-before-discovery handoff, and whether it can be parallel or scoped to the buffered hints.

## Notes

2026-12-01: the query-semantics plan's 'Watch Registrations Derived from Listings' is this bead's end state, decided as Q17 (as recommended): an observing root registers one non-recursive watch per directory as it lists it, so what is watched equals what was listed, open returns without waiting for registration, and the revalidation walk after a cold scan can be scoped to buffered hints. Scheduled after the stack's watch fixes (#219, #220).
