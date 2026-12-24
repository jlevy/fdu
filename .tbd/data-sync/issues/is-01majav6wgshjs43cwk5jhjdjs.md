---
type: is
id: is-01majav6wgshjs43cwk5jhjdjs
title: Prepare a performance-only patch release after Campaign 3 lands (no tag or publish)
kind: task
status: in_progress
priority: 1
version: 3
delegate: claude-code@vm
labels:
  - performance
dependencies: []
parent_id: is-01mah6pkjhjrpks61d78xfdtrg
hold: null
hold_until: null
created_at: 2026-12-23T20:52:50.704Z
updated_at: 2026-12-24T16:58:13.597Z
started_at: 2026-12-24T16:57:26.244Z
---
Semver check as a patch against v0.8.0, changelog and release notes drafted from recorded Linux and macOS evidence, stability pass. Tagging and publishing need the maintainer's explicit go-ahead for that release.

## Notes

Draft PR #512 prepares 0.8.1. Merging it makes the release commit, so it waits for the maintainer.
