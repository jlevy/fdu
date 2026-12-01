---
type: is
id: is-01m8q21t39tfrsxmbpmwprpfr6
title: Continuations that resume by position (opt-in), decided as Q5
kind: task
status: in_progress
priority: 3
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T20:23:58.313Z
updated_at: 2026-12-01T23:01:54.468Z
started_at: 2026-12-01T02:02:31.237Z
---
Plan B U9, decided 2026-11-30 as Q5 (as recommended). Continue gains on_moved: Fail | Resume (default Fail). Resume continues the record's structural position at the current version; each page reports the version it read; a removed position resumes at its successor. Guarantee: entries present throughout appear exactly once in order; entries inserted or removed mid-chain at most once; changes() from the first to the last version names every path that may differ. No historical image. When implemented, amends the paging rules in the opened-root plan and the engine architecture together. Depends on the public-types step (fdu-o7xt), since Continue is a caller-built variant. Corresponds to jlevy/fdu#215 F26 and decision 1.
