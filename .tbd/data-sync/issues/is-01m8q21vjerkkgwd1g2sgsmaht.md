---
type: is
id: is-01m8q21vjerkkgwd1g2sgsmaht
title: "Proposal: a folder's dominant key as a row shape option"
kind: task
status: in_progress
priority: 3
version: 6
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels:
  - needs-decision
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T20:23:59.822Z
updated_at: 2026-12-01T02:10:36.225Z
started_at: 2026-11-30T23:08:56.910Z
---
Plan B U10, awaiting the maintainer's decision. A RowShape option on Lookup and tree rows: a directory row carries its largest key by bytes at a requested level, with its share, read from maintained tallies; nothing new retained. Non-raw levels follow U4.

## Notes

2026-11-30, Review A on jlevy/fdu#223 (https://github.com/jlevy/fdu/pull/223#issuecomment-7294021912) finding A6: moved to 'Awaiting a Second Caller' in the semantics plan. One consumer; it composes from one extensions report per row. Comes back when a second caller, or an fdu surface such as a terminal tree column, needs it (Q18).
