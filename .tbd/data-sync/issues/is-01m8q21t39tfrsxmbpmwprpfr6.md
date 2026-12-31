---
type: is
id: is-01m8q21t39tfrsxmbpmwprpfr6
title: Continuations that resume by position (opt-in), decided as Q5
kind: task
status: in_progress
priority: 2
version: 13
spec_path: docs/project/specs/active/plan-2026-12-30-fdu-opened-root-and-graph-roadmap.md
delegate: antigravity-7b791e1d@spud10.local
labels: []
dependencies:
  - type: blocks
    target: is-01mb4m7t5z1a3q1vs3157h3z17
parent_id: is-01m8q20x6qazp6bqz7d4na16d7
hold: null
hold_until: null
created_at: 2026-11-30T20:23:58.313Z
updated_at: 2026-12-31T08:57:38.547Z
started_at: 2026-12-01T02:02:31.237Z
---
Plan B U9, decided 2026-11-30 as Q5 (as recommended). Continue gains on_moved: Fail | Resume (default Fail). Resume continues the record's structural position at the current version; each page reports the version it read; a removed position resumes at its successor. Guarantee: entries present throughout appear exactly once in order; entries inserted or removed mid-chain at most once; changes() from the first to the last version names every path that may differ. No historical image. When implemented, amends the paging rules in the opened-root plan and the engine architecture together. Depends on the public-types step (fdu-o7xt), since Continue is a caller-built variant. Corresponds to jlevy/fdu#215 F26 and decision 1.

## Notes

2026-12-01, Q24: U9 moved into must-land gate (P2).

2026-12-30 (PR #519 Review A, A1 & A2): Keep strict Fail as default. Specify Resume as ordered live enumeration from first_version (each page reporting actual page_version, explicitly marking mixed chains); drop exact-replay-to-last promise (live clients consume changes(after=first_version), reread at current version, and resync on reset/overflow/unknown/eviction). Define persistence by (stable ordering key AND continuous eligibility); handle dir<->non-dir cross-partition moves, bound successor search, specify token consumption timing and Filter-inclusive record byte bounds.

2026-12-31 (Stack #521 Layer 3): Implemented on branch feat/roadmap-3-live-paging-and-changes, PR #523, commit b27a4a9d7. Passed local make check + make cross-lint; awaiting PR #523 CI and merge before closing.
