---
type: is
id: is-01m8q21e1n591wqaard2tyshph
title: Subtree and literal path-prefix scope in the opened selection filter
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
created_at: 2026-11-30T20:23:45.973Z
updated_at: 2026-12-01T02:02:31.300Z
started_at: 2026-11-30T23:08:56.905Z
---
Plan B U6. EntrySelection.under: Option<PortablePath>. Flat and Aggregate seek the subtree's key range in path order; reports start their walk at that directory; unfiltered summaries and tallies read its maintained roll-up. Python field; the CLI already scopes by path. Verified: equals an ancestor predicate over the whole root, with work proportional to the subtree.

## Notes

2026-11-30: absorbs ledger gap G10 (docs/project/reviews/review-2026-11-30-embedder-gap-ledger.md). The predicate is a literal portable-path prefix in U1's filter: a prefix ending in / names a subtree; any other prefix admits every entry whose portable path continues it; a prefix ending inside a percent escape is refused. Flat and Aggregate seek the key range; a report starts at the deepest directory the prefix names; an unfiltered subtree summary reads that directory's roll-up. A caller holding a prefix as a string no longer translates it into escaped, anchored globs.
