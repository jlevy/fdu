---
type: is
id: is-01m8ta9yg2avn1jrdv668pdgb2
title: "PR #239 B2: review A disposition lacks its marker, says not ready, and misquotes P2's case"
kind: bug
status: in_progress
priority: 2
version: 2
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m8ta9xte82a1da4508sekw80
hold: null
hold_until: null
created_at: 2026-12-02T02:45:56.866Z
updated_at: 2026-12-02T04:17:02.081Z
started_at: 2026-12-02T04:17:02.079Z
---
Low. https://github.com/jlevy/fdu/pull/239#issuecomment-7332910188. issuecomment-7332294606 has no tbd:dispositions marker, ends 'Not marked ready and not merged' though the PR has been ready since 2026-12-02T00:41:11Z, and its A2 row quotes P2's case with the wrong quote. Fix: edit the comment to add the marker and correct both, noting the edit.
