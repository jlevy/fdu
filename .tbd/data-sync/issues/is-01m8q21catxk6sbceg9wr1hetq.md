---
type: is
id: is-01m8q21catxk6sbceg9wr1hetq
title: One admission-only selection filter for every opened projection; report rows carry portable_path and classification; nanosecond instants in Python
kind: task
status: in_progress
priority: 2
version: 14
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies:
  - type: blocks
    target: is-01m8qaqe1xz4h52p7b74bf5fq8
  - type: blocks
    target: is-01m8q21d6x5kqsbkcdf8m1gk5v
  - type: blocks
    target: is-01m8q21e1n591wqaard2tyshph
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T20:23:44.217Z
updated_at: 2026-12-01T02:03:29.603Z
started_at: 2026-11-30T23:08:56.902Z
---
Plan B U1, decided as Q1 (2026-11-30, as recommended). Core: one admission-only filter value designed from fdu's own predicates, replacing EntrySelection, taken by Flat, Aggregate, and Report inside an opened read and by Lookup with a selection (G5): one ignored axis (IgnoredEntries, no exclude_ignored flag); one inclusive size range; path predicates (include and exclude globs, a literal subtree or prefix per U6, literal ancestor components); name predicates in one list under one rule (logical extension, terminal suffix, or exact name; any match admits); classification ids (U2); kinds and a time window; validation in fdu that refuses every filter that admits nothing, against the portable grammar G12 fixes (so U1 ships with or after G12); presentation bounds off the filter. Report file rows and tree nodes inside an opened read carry portable_path, and file rows carry NameClassification when RowShape asks. Python: the same filter in fdu.opened, replacing EntrySelection; ReportProjection takes it; Selection.since/before also accept int nanoseconds. Command line: the one-shot query adopts the same filter in the same minor release if its flags are ready, otherwise the next; one-shot reports keep native names. Depends on the public-types step (fdu-o7xt). Verified: every EntrySelection using at most one kind of name predicate maps to a filter admitting the same set; one combining terminal suffixes with logical extensions or exact names (an intersection today) maps to the union, pinned by a test and named in the changelog and the Python migration note; report vs Flat and Aggregate agreement; portable_path round trip through Lookup; +/-1 ns window edges from Rust and Python.

## Notes

2026-11-30, Review A on jlevy/fdu#223 (https://github.com/jlevy/fdu/pull/223#issuecomment-7294021912) finding A2: U1 no longer promotes EntrySelection. EntrySelection mirrors MetaBrowser's CatalogQuery validation (fdu-8w5k), states the ignored filter twice (exclude_ignored beside query.ignored), combines its name lists by two rules, and embeds display bounds. U1 now defines one admission-only filter from fdu's own predicates: one ignored axis, one inclusive size range, path predicates (globs, a literal subtree or prefix per U6, literal ancestor components), name predicates in one list under one rule, classification ids (U2), kinds and a time window, validation in fdu that refuses every filter that admits nothing, and presentation bounds off the filter. Its content is the semantics plan's Q1. The WIP snapshot on claude/wip-wt-fdu-sem (20d36b8b) is built on EntrySelection and is reworked under Q1.
