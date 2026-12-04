---
type: is
id: is-01m8zk43rk0gb3c0zn4rf3sw7f
title: Document manual QA for scanner changes after landing
kind: task
status: closed
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels:
  - structure
dependencies: []
parent_id: is-01m8ykc588h9rr35hnvgqwtyff
hold: null
hold_until: null
review: null
created_at: 2026-12-04T03:56:14.994Z
updated_at: 2026-12-04T08:34:03.390Z
started_at: 2026-12-04T03:58:48.193Z
closed_at: 2026-12-04T08:34:03.390Z
close_reason: "Manual QA runbook, per-language extraction reference and supporting corpus commands are in reviewed draft #303. Final commit 7f62ac41 passed all 21 general CI jobs and native Lean 47296821294. Production graph qualification remains tracked in fdu-cdeq."
resolution: null
duplicate_of: null
---
Provide a copyable procedure for checking a landed scanner commit against pinned sources, native oracles, per-facet coverage, split/EmptySink stability and registered baseline. Include actionable failure handling, evidence recording, and separate speed qualification.

## Notes

Draft #303 documents manual QA and exact currently emitted entity kinds, fields and relationship evidence per language. Current docs at 7f62ac41b5aa734cc8fa73090b831480141898c3 include per-kind Python results and preserve graph evidence after all checks. Core fixtures, schema/graph, formatting and source-policy checks passed; full final-head hosted CI is tracked in the PR.
