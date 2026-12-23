---
type: is
id: is-01maj4fz26s5fnxt9k64qvjw8a
title: "Land GitHub Stack #505 (Campaign 3 Tier 1 PRs #496-#501, #503, #504) to main"
kind: task
status: open
priority: 1
version: 4
spec_path: docs/project/guides/performance-tier-2-linux-handoff.md
labels:
  - performance
  - campaign-3
dependencies:
  - type: blocks
    target: is-01maj4g3t2jm4ppj44qtrvxy3t
  - type: blocks
    target: is-01maj4mhhzsvw3pcmabnee0j3h
parent_id: is-01mah6pkjhjrpks61d78xfdtrg
created_at: 2026-12-23T19:01:50.732Z
updated_at: 2026-12-23T19:58:01.551Z
---
After explicit maintainer merge confirmation (github-merge: confirm-session), mark Stack #505 ready and land all 8 PRs (#496, #497, #498, #499, #500, #501, #503, #504) bottom-up into main using merge commits (gh stack merge <PR> --merge per AGENTS.md). Never run gh stack sync or gh stack rebase, never force-push, and verify tree hashes (git rev-parse <commit>^{tree}) on any GitHub-rewritten upper layer before merging.

## Notes

All 8 PRs in formal GitHub Stack #505 (#496, #497, #498, #499, #500, #501, #503, #504) are marked READY FOR REVIEW (draft=false), independently reviewed (per-layer + Two-Level Stack Assessment APPROVE), and 21/21 CI green. Awaiting explicit maintainer merge confirmation (github-merge: confirm-session) to land bottom-up via gh stack merge <PR> --yes --merge.
