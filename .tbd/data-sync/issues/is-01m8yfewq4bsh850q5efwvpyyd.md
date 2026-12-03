---
type: is
id: is-01m8yfewq4bsh850q5efwvpyyd
title: Refresh the semantic delivery map and active prerequisites
kind: task
status: closed
priority: 2
version: 4
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10
labels: []
dependencies: []
parent_id: is-01m8q1vznwtwy1xk310k9zvt3f
hold: null
hold_until: null
review: null
created_at: 2026-12-03T17:32:59.491Z
updated_at: 2026-12-03T17:58:58.905Z
started_at: 2026-12-03T17:33:27.568Z
closed_at: 2026-12-03T17:58:58.890Z
close_reason: "Draft #267 at 219ff200 reconciled 48 tracked beads with the delivery map, verified dependencies and stack membership, passed exact CI 47165791367 and Astra Review B. The plan updates in #271 add the new Metabrowser handoff bead. Production ownership and scanner acceptance remain on their own beads. https://github.com/jlevy/fdu/pull/267#issuecomment-7387070831"
resolution: null
duplicate_of: null
---
Reconcile staged drafts, current scanner design prerequisites, independent foundation measurements, and downstream graph writer and Metabrowser work with the bead dependencies. Link the native stack review.

## Notes

Draft #267 refreshes the plan Delivery Map under fdu-0dc4. fdu-xwit now depends on mechanical refactor fdu-av9g, scanner-facing event acceptance fdu-og5l, and paired evidence fdu-7oxa. The draft also incorporates the existing B4 producer-ownership proposal for independent review under fdu-jx8n.
