---
type: is
id: is-01majec9qw53ewncqyafnj5mva
title: "Multi-root pool: finish large roots in place with all workers instead of rewalking them"
kind: bug
status: closed
priority: 1
version: 3
labels:
  - performance
  - linux
dependencies:
  - type: blocks
    target: is-01maj4fz26s5fnxt9k64qvjw8a
parent_id: is-01mah6pkjhjrpks61d78xfdtrg
review: null
created_at: 2026-12-23T21:54:36.411Z
updated_at: 2026-12-24T13:00:13.655Z
closed_at: 2026-12-24T13:00:13.655Z
close_reason: "Not needed: a large root now costs at most one attempt bounded at 256 entries before the caller's workers walk it, so there is no full rewalk left to avoid."
resolution: null
duplicate_of: null
---
Review A of PR #506 (A2, A3, A4, A6): giving a root back repeats its partial walk, so a 200,000-file directory and roots just past the cap are up to 2x slower than v0.8.0, and roots analyzed on one worker are slower where files are large. Promote the root in place: continue the walk from its queue with the caller's workers, and analyze with the caller's workers, under a gate so total workers never exceed the caller's budget.
