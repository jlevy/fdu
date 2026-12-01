---
type: is
id: is-01m8sbq6sez2bzm4x783p7jcvz
title: "Address PR #223 review C: bring the pull request map and stack wording current, finish decided wording, and Q13's worst cases"
kind: task
status: in_progress
priority: 1
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies: []
hold: null
hold_until: null
created_at: 2026-12-01T17:51:25.486Z
updated_at: 2026-12-01T17:51:28.037Z
started_at: 2026-12-01T17:51:28.037Z
---
Review C on jlevy/fdu#223 (comment 7300569624, head 88df33e) found five Low findings and two suggestions. Fix C1 (stale PR-map rows: #236, #237, #238 merged or opened, fdu-hs34 done), C2 (the plans call #220 the stack top; the formal stack #219 to #235 is open and approved), C3 (pending wording; beads fdu-qxjo, fdu-jwor, fdu-e0dm), C5 (A3's fallback names both of Q13's worst cases); take C6 and C7 if cheap and correct. Leave C4 and the G9/Q2 recent-versus-files --sort time text (88df33ef, fdu-oabb) alone: the maintainer has not decided that design. Post one tbd:dispositions comment with the CI result.
