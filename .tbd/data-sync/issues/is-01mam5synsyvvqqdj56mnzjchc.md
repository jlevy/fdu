---
type: is
id: is-01mam5synsyvvqqdj56mnzjchc
title: "Windows: ControlTable detach leaves stale rules for a directory spelled two ways"
kind: bug
status: in_progress
priority: 2
version: 2
delegate: antigravity-69bbc30a@spud10.local
labels: []
dependencies: []
hold: null
hold_until: null
created_at: 2026-12-24T14:03:15.512Z
updated_at: 2026-12-24T15:30:28.717Z
started_at: 2026-12-24T15:30:28.716Z
---
control.rs detach and release_charge use the caller's spelling, so on Windows a public ControlTable caller who upserts a/b and removes a\b leaves the byte-keyed index entry behind, and a longer spelling can underflow retained_cost. Already in v0.8.0 on every platform; PR #506 fixed it on Unix only. fdu's own walks use one spelling. Reported by the macOS review on PR #506, which plans the fix as Layer 11.
