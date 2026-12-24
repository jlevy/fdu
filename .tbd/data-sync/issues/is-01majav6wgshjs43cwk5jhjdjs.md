---
type: is
id: is-01majav6wgshjs43cwk5jhjdjs
title: Prepare a performance-only patch release after Campaign 3 lands (no tag or publish)
kind: task
status: in_progress
priority: 1
version: 4
delegate: claude-code@vm
labels:
  - performance
dependencies: []
parent_id: is-01mah6pkjhjrpks61d78xfdtrg
hold: null
hold_until: null
created_at: 2026-12-23T20:52:50.704Z
updated_at: 2026-12-24T17:33:16.242Z
started_at: 2026-12-24T16:57:26.244Z
---
Semver check as a patch against v0.8.0, changelog and release notes drafted from recorded Linux and macOS evidence, stability pass. Tagging and publishing need the maintainer's explicit go-ahead for that release.

## Notes

PR #512 ready at 8dd96054: CI green, reviews A and B answered, gate and automount passed on main 68757707. Waits for the maintainer's go-ahead to merge, then the release checklist from step 2.
