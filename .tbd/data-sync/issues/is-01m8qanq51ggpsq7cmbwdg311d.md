---
type: is
id: is-01m8qanq51ggpsq7cmbwdg311d
title: "PR #223 A2: U1 adopts EntrySelection, shaped to the old integration and stating the ignored predicate twice (High)"
kind: bug
status: closed
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qan6bs7g5b5n6xhaghr22m
hold: null
hold_until: null
created_at: 2026-11-30T22:54:39.265Z
updated_at: 2026-11-30T23:21:18.768Z
started_at: 2026-11-30T22:54:45.932Z
closed_at: 2026-11-30T23:21:18.768Z
close_reason: "Fixed in 452aabe: U1 is one admission-only filter designed from fdu's predicates, with EntrySelection's history and the reasons not to promote it recorded; Q1 holds the content choices with a recommendation. fdu-2lvx retitled and annotated."
resolution: null
duplicate_of: null
---
High. Plan 2 lines 164-170 and 483-489 at ed367083; query_selection.rs 398-443 and 613-623 on main. EntrySelection's validation mirrors MetaBrowser's CatalogQuery, exclude_ignored repeats query.ignored (ignored=Only with exclude_ignored admits nothing). Fix: restate U1 as one selection model designed from fdu's predicates (one ignored axis, a decision on name lists versus globs, validation independent of CatalogQuery) and make those choices open question 1. PR #223, review https://github.com/jlevy/fdu/pull/223#issuecomment-7294021912
