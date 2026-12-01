---
type: is
id: is-01m8qt7tycntrw09exbp9b8dhm
title: "Plan Q2 and G9 (#223): recent is its own ranked view; files --sort time is the one-read route to pure recency"
kind: task
status: closed
priority: 2
version: 3
labels: []
dependencies: []
parent_id: is-01m8qry7ew5vh6xb49spfayavb
created_at: 2026-12-01T03:26:41.612Z
updated_at: 2026-12-01T18:21:41.862Z
closed_at: 2026-12-01T04:03:16.613Z
close_reason: "Recorded in G9 and Q2 of the plan on #223 (88df33ef)."
resolution: null
duplicate_of: null
---
Deferred from PR #235 review E3 (https://github.com/jlevy/fdu/pull/235#issuecomment-7299157528). The coordinator decided on 2026-12-01 that recent is its own ranked view (files ranked by recency, ignored entries last) and that files --sort time stays a pure time sort; #235 now says so in the design principles, skill, usage guide, help, README, and changelog. The plan on #223 still describes recent as a preset (Q2) and says pure recency over an opened root takes two reads (G9). Update Q2 and G9 in the plan on #223 to record the decision and name files --sort time as the one-read route to pure recency. Waits on whoever owns #223; this pass was told not to touch it.

## Notes

2026-12-01: the maintainer decided the recent/sort design: option A ("option A seems cleanest"), refined the same day to "--sort is strict, and recent is the heuristic view". Any explicit sort, on any view and on recent too, is exact order by that key, with no demotion; recent ranks gitignored files last only when the caller chooses no sort; --ignored exclude|include|only still applies to recent. Rejected: B (every time sort demotes ignored files), C (an explicit --ignored-last option with recent as a preset; a compatible later addition if that need appears), D (drop the demotion, rejected under Q2). Why A: an explicit sort means what it says; pure recency is one read everywhere; no new option on any interface; --ignored still includes or omits gitignored files. Accepted cost: the ranking does not compose with other sorts, so "largest files, gitignored last" is not available.

Recorded in G9 and Q2 of the plan on #223 in 6c232756 (review C's C4, with C6 and C7). At 48e409e3, #235 still ranks recent under an explicit --sort time (ViewSpec::ranks_ignored_last asks only that the view sort by time); #235 is changed to match.

Added to this bead while it is closed, without reopening it: tbd refuses to claim a closed bead ("closed — reopen it first"). Its scope, recording the decision in G9 and Q2, is done, so it stays closed.
