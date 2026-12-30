---
type: is
id: is-01m8q21t39tfrsxmbpmwprpfr6
title: Continuations that resume by position (opt-in), decided as Q5
kind: task
status: open
priority: 2
version: 9
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: null
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T20:23:58.313Z
updated_at: 2026-12-30T15:53:26.544Z
started_at: 2026-12-01T02:02:31.237Z
---
Plan B U9, decided 2026-11-30 as Q5 (as recommended). Continue gains on_moved: Fail | Resume (default Fail). Resume continues the record's structural position at the current version; each page reports the version it read; a removed position resumes at its successor. Guarantee: entries present throughout appear exactly once in order; entries inserted or removed mid-chain at most once; changes() from the first to the last version names every path that may differ. No historical image. When implemented, amends the paging rules in the opened-root plan and the engine architecture together. Depends on the public-types step (fdu-o7xt), since Continue is a caller-built variant. Corresponds to jlevy/fdu#215 F26 and decision 1.

## Notes

2026-12-01, Q24 (decided by maintainer on review A of jlevy/metabrowser#1003): U9 implementation moved into must-land gate (P2). Metabrowser /api/catalog spans pages past MAX_PAGE_ROWS (4,096), so listings fail while discovery commits.

2026-12-30 (#516 Track A 1.2): Unblocked (fdu-o7xt / #242 shipped in 0.7.0). Verified on v0.8.1: opened/read.rs still returns Err(Error::ContinuationStale) whenever record.version != version even though ContinuationRecord holds ChildPosition / PortablePath. Add ContinuePolicy::{Fail, Resume} (default Fail), ReadProjection::continue_with_policy, first_version retention, and page_version/first_version on TreePage/FlatPage.
