---
type: is
id: is-01maj4fz26s5fnxt9k64qvjw8a
title: "Land GitHub Stack #505 (Campaign 3 Tier 1 PRs #496-#501, #503, #504) to main"
kind: task
status: open
priority: 1
version: 7
spec_path: docs/project/guides/performance-tier-2-linux-handoff.md
labels:
  - performance
  - campaign-3
dependencies:
  - type: blocks
    target: is-01maj4mhhzsvw3pcmabnee0j3h
  - type: blocks
    target: is-01majav6wgshjs43cwk5jhjdjs
parent_id: is-01mah6pkjhjrpks61d78xfdtrg
created_at: 2026-12-23T19:01:50.732Z
updated_at: 2026-12-23T21:08:50.243Z
---
After explicit maintainer merge confirmation (github-merge: confirm-session), mark Stack #505 ready and land all 8 PRs (#496, #497, #498, #499, #500, #501, #503, #504) bottom-up into main using merge commits (gh stack merge <PR> --merge per AGENTS.md). Never run gh stack sync or gh stack rebase, never force-push, and verify tree hashes (git rev-parse <commit>^{tree}) on any GitHub-rewritten upper layer before merging.

## Notes

Conditional merge authorization given 2026-12-23; the conditions (a)-(d) are in the notes of fdu-plyw. Also depends on fdu-ngqy.
