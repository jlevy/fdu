---
type: is
id: is-01m8q21catxk6sbceg9wr1hetq
title: One admission-only selection filter for every opened projection; report rows carry portable_path and classification; nanosecond instants in Python
kind: task
status: in_progress
priority: 2
version: 27
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: antigravity-7b791e1d@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01m8qaqe1xz4h52p7b74bf5fq8
  - type: blocks
    target: is-01m8q21d6x5kqsbkcdf8m1gk5v
  - type: blocks
    target: is-01m8q21e1n591wqaard2tyshph
  - type: blocks
    target: is-01mb3tep705k2f8z05mzaed60q
  - type: blocks
    target: is-01m8q21fyhp8nptgj2v17mj6v1
  - type: blocks
    target: is-01m8q21tt18ec7s67ehmh547db
  - type: blocks
    target: is-01m8qaqfs1cr6j3t4k0c3ysbba
  - type: blocks
    target: is-01mb3tesn2q957p4tq30z4fnck
  - type: blocks
    target: is-01m8q21t39tfrsxmbpmwprpfr6
  - type: blocks
    target: is-01mb4m7t5z1a3q1vs3157h3z17
  - type: blocks
    target: is-01m8q1t9chv65krez4d1w50hj8
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T20:23:44.217Z
updated_at: 2026-12-31T01:27:49.117Z
started_at: 2026-11-30T23:08:56.902Z
---
Plan B U1, decided as Q1 (2026-11-30, as recommended). Core: one admission-only filter value designed from fdu's own predicates, replacing EntrySelection, taken by Flat, Aggregate, and Report inside an opened read and by Lookup with a selection (G5): one ignored axis (IgnoredEntries, no exclude_ignored flag); one inclusive size range; path predicates (include and exclude globs, a literal subtree or prefix per U6, literal ancestor components); name predicates in one list under one rule (logical extension, terminal suffix, or exact name; any match admits); classification ids (U2); kinds and a time window; validation in fdu that refuses every filter that admits nothing, against the portable grammar G12 fixes (so U1 ships with or after G12); presentation bounds off the filter. Report file rows and tree nodes inside an opened read carry portable_path, and file rows carry NameClassification when RowShape asks. Python: the same filter in fdu.opened, replacing EntrySelection; ReportProjection takes it; Selection.since/before also accept int nanoseconds. Command line: the one-shot query adopts the same filter in the same minor release if its flags are ready, otherwise the next; one-shot reports keep native names. Depends on the public-types step (fdu-o7xt). Verified: every EntrySelection using at most one kind of name predicate maps to a filter admitting the same set; one combining terminal suffixes with logical extensions or exact names (an intersection today) maps to the union, pinned by a test and named in the changelog and the Python migration note; report vs Flat and Aggregate agreement; portable_path round trip through Lookup; +/-1 ns window edges from Rust and Python.

## Notes

2026-12-30 (#516 2.2, Q1, Q25; PR #519 Review A, A3, A5, A6, A7, A16): Compile unified Filter once in fdu-core against (scope, registry, time, size, path_identity). Separate admission, traversal pruning (unifying excluded-ancestor pruning across Flat/Aggregate/Report), and structural context; define explicit directory size/time semantics so Flat/Aggregate/Report never silently disagree. Publish exact composition truth table (OR within list, AND across axes, cross-classification union, unknown IDs, size<n, +-1 ns, pre-epoch, reject Python bools, overflow) using logical_extension()/canonical_extension(). Distinguish Subtree scope from lexical Prefix; resolve scope before work prediction; publish canonical root-relative portable identity on one-shot file rows and graph file records.
