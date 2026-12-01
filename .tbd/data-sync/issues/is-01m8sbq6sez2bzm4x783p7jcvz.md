---
type: is
id: is-01m8sbq6sez2bzm4x783p7jcvz
title: "Address PR #223 review C: bring the pull request map and stack wording current, finish decided wording, and Q13's worst cases"
kind: task
status: closed
priority: 1
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies: []
hold: null
hold_until: null
created_at: 2026-12-01T17:51:25.486Z
updated_at: 2026-12-01T18:07:23.584Z
started_at: 2026-12-01T17:51:28.037Z
closed_at: 2026-12-01T18:07:23.584Z
close_reason: "Review C on PR #223 addressed in 94738cf9 (C1, C2, C3, C5 fixed; beads fdu-qxjo, fdu-jwor, fdu-e0dm updated); C4 left for the maintainer's decision; C6 and C7 declined with reasons. CI run 46709134326 green, 21/21. Dispositions: https://github.com/jlevy/fdu/pull/223#issuecomment-7320435975"
resolution: null
duplicate_of: null
---
Review C on jlevy/fdu#223 (comment 7300569624, head 88df33e) found five Low findings and two suggestions. Fix C1 (stale PR-map rows: #236, #237, #238 merged or opened, fdu-hs34 done), C2 (the plans call #220 the stack top; the formal stack #219 to #235 is open and approved), C3 (pending wording; beads fdu-qxjo, fdu-jwor, fdu-e0dm), C5 (A3's fallback names both of Q13's worst cases); take C6 and C7 if cheap and correct. Leave C4 and the G9/Q2 recent-versus-files --sort time text (88df33ef, fdu-oabb) alone: the maintainer has not decided that design. Post one tbd:dispositions comment with the CI result.
