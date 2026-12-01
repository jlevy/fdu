---
type: is
id: is-01m8qvhknbbgr3d77h84v34wnj
title: "PR #236 B3: warnings-policy preflight logic has no committed test"
kind: bug
status: in_progress
priority: 2
version: 2
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qvhhjxkgaa2px475f9ejt1
hold: null
hold_until: null
created_at: 2026-12-01T03:49:30.410Z
updated_at: 2026-12-01T03:49:36.590Z
started_at: 2026-12-01T03:49:36.590Z
---
Low. Makefile:147-173. Inline shell decision logic with only a manual run as evidence; CI never runs it. Fix: move logic to a tested script, run the test in make check and CI. Review: https://github.com/jlevy/fdu/pull/236#issuecomment-7300015807
