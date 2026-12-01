---
type: is
id: is-01m8q21catxk6sbceg9wr1hetq
title: One admission-only selection filter for every opened projection; report rows carry portable_path and classification; nanosecond instants in Python
kind: task
status: in_progress
priority: 2
version: 10
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T20:23:44.217Z
updated_at: 2026-12-01T02:02:31.247Z
started_at: 2026-11-30T23:08:56.902Z
---
Plan B U1. Core: ReportRequest takes an EntrySelection where it took the query's Selection, so Flat, Aggregate, and reports share one selection type. Inside an opened read, report file rows and tree nodes carry portable_path, and file rows carry NameClassification when RowShape asks. Python: ReportProjection takes EntrySelection; Selection.since/before also accept int nanoseconds. CLI unchanged; one-shot reports keep native names. Verified: report vs Flat+Aggregate agreement, portable_path round trip through Lookup, +/-1 ns window edges from Rust and Python.

## Notes

2026-11-30, Review A on jlevy/fdu#223 (https://github.com/jlevy/fdu/pull/223#issuecomment-7294021912) finding A2: U1 no longer promotes EntrySelection. EntrySelection mirrors MetaBrowser's CatalogQuery validation (fdu-8w5k), states the ignored filter twice (exclude_ignored beside query.ignored), combines its name lists by two rules, and embeds display bounds. U1 now defines one admission-only filter from fdu's own predicates: one ignored axis, one inclusive size range, path predicates (globs, a literal subtree or prefix per U6, literal ancestor components), name predicates in one list under one rule, classification ids (U2), kinds and a time window, validation in fdu that refuses every filter that admits nothing, and presentation bounds off the filter. Its content is the semantics plan's Q1. The WIP snapshot on claude/wip-wt-fdu-sem (20d36b8b) is built on EntrySelection and is reworked under Q1.
