---
type: is
id: is-01m8q21e1n591wqaard2tyshph
title: Subtree scope for opened selections (EntrySelection.under)
kind: task
status: open
priority: 2
version: 1
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
created_at: 2026-11-30T20:23:45.973Z
updated_at: 2026-11-30T20:23:45.973Z
---
Plan B U6. EntrySelection.under: Option<PortablePath>. Flat and Aggregate seek the subtree's key range in path order; reports start their walk at that directory; unfiltered summaries and tallies read its maintained roll-up. Python field; the CLI already scopes by path. Verified: equals an ancestor predicate over the whole root, with work proportional to the subtree.
