---
type: is
id: is-01m8q21t39tfrsxmbpmwprpfr6
title: Continuations that resume by position (opt-in), decided as Q5
kind: task
status: open
priority: 2
version: 7
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: null
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T20:23:58.313Z
updated_at: 2026-12-01T23:02:35.324Z
started_at: 2026-12-01T02:02:31.237Z
---
Plan B U9, decided 2026-11-30 as Q5 (as recommended). Continue gains on_moved: Fail | Resume (default Fail). Resume continues the record's structural position at the current version; each page reports the version it read; a removed position resumes at its successor. Guarantee: entries present throughout appear exactly once in order; entries inserted or removed mid-chain at most once; changes() from the first to the last version names every path that may differ. No historical image. When implemented, amends the paging rules in the opened-root plan and the engine architecture together. Depends on the public-types step (fdu-o7xt), since Continue is a caller-built variant. Corresponds to jlevy/fdu#215 F26 and decision 1.

## Notes

2026-12-01, Q24 (decided by the maintainer on review A of jlevy/metabrowser#1003, https://github.com/jlevy/metabrowser/pull/1003#issuecomment-7325462255): U9's implementation moves into Must Land Before an Embedder Integration Is Rebuilt (step 12 of the recommended order), so P2, matching the other open must-land items. Design unchanged (Q5; default on_moved: Fail). Need verified against Metabrowser at f5cc74682: /api/catalog asks for pages of budget.max_files rows (events_route.py:1430; INVENTORY_MAX_FILES), more than fdu's MAX_PAGE_ROWS (4,096, engine_contract.rs:771), so the listing spans pages and cannot finish while discovery commits. Recorded on jlevy/fdu#223 at 48825b68.
