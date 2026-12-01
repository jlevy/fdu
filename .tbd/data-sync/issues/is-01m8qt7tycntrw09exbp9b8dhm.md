---
type: is
id: is-01m8qt7tycntrw09exbp9b8dhm
title: "Plan Q2 and G9 (#223): recent is its own ranked view; files --sort time is the one-read route to pure recency"
kind: task
status: closed
priority: 2
version: 2
labels: []
dependencies: []
parent_id: is-01m8qry7ew5vh6xb49spfayavb
created_at: 2026-12-01T03:26:41.612Z
updated_at: 2026-12-01T04:03:16.613Z
closed_at: 2026-12-01T04:03:16.613Z
close_reason: "Recorded in G9 and Q2 of the plan on #223 (88df33ef)."
resolution: null
duplicate_of: null
---
Deferred from PR #235 review E3 (https://github.com/jlevy/fdu/pull/235#issuecomment-7299157528). The coordinator decided on 2026-12-01 that recent is its own ranked view (files ranked by recency, ignored entries last) and that files --sort time stays a pure time sort; #235 now says so in the design principles, skill, usage guide, help, README, and changelog. The plan on #223 still describes recent as a preset (Q2) and says pure recency over an opened root takes two reads (G9). Update Q2 and G9 in the plan on #223 to record the decision and name files --sort time as the one-read route to pure recency. Waits on whoever owns #223; this pass was told not to touch it.
