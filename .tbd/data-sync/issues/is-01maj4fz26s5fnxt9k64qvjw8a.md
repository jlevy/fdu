---
type: is
id: is-01maj4fz26s5fnxt9k64qvjw8a
title: "Land GitHub Stack #505 (Campaign 3 Tier 1 PRs #496-#501, #503, #504) to main"
kind: task
status: closed
priority: 1
version: 9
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
review: null
created_at: 2026-12-23T19:01:50.732Z
updated_at: 2026-12-24T16:56:35.864Z
closed_at: 2026-12-24T16:56:35.864Z
close_reason: "Merged 2026-12-24 16:40 UTC, bottom-up with merge commits: #496-#501, #503, #504, #506, #510, #511. main 68757707 has the same tree as #511's reviewed head; CI 21/21 green on main."
resolution: null
duplicate_of: null
---
After explicit maintainer merge confirmation (github-merge: confirm-session), mark Stack #505 ready and land all 8 PRs (#496, #497, #498, #499, #500, #501, #503, #504) bottom-up into main using merge commits (gh stack merge <PR> --merge per AGENTS.md). Never run gh stack sync or gh stack rebase, never force-push, and verify tree hashes (git rev-parse <commit>^{tree}) on any GitHub-rewritten upper layer before merging.

## Notes

Formal GitHub Stack #505 now holds all 11 verified layers: #496, #497, #498, #499, #500, #501, #503, #504 (Ready, 21/21 green), #506 (f7dbdc803, Draft pending maintainer decision on extreme-shape deltas, 21/21 green, full Linux gate + 7/7 automount VM passed), #510 (76bc89eeb, Ready, 21/21 green, Review B APPROVE, macOS exp-258..exp-262 + 20 CLI shapes + 40/40 C1 hang runs, zero engine changes), and #511 (c0022ecc6, Ready, 21/21 green, Review B APPROVE, cold-path fixes for fdu-6hh2 and fdu-6d97, full local macOS make check + 5-target cross-lint passed). Waiting only for explicit maintainer confirmation (github-merge: confirm-session) to mark #506 ready and land all 11 layers bottom-up via gh stack merge <PR> --merge.
