---
type: is
id: is-01m8q1wcgh39kq8wsnd9c821sk
title: Bounded and impact-only change polls
kind: task
status: in_progress
priority: 2
version: 2
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
delegate: claude-code@vm
labels:
  - performance
dependencies: []
parent_id: is-01m8pvv98qtse81qex61mre9b8
hold: null
hold_until: null
created_at: 2026-11-30T20:21:00.560Z
updated_at: 2026-11-30T23:08:56.914Z
started_at: 2026-11-30T23:08:56.914Z
---
Plan A item 6 (A9). ChangeRequest gains max_commits: Option<NonZeroU32> and detail: Commits (default) | Impact; Python changes() takes both. A bounded poll returns the oldest commits up to the bound and a cursor after the last; an impact poll returns the version range, union impact and bounded dirty paths, and state, without commit bodies. Journal unchanged. Verified: concatenated bounded polls equal one unbounded poll; impact union equals the full commits' union. Measured motivation: following discovery decodes 26 us per change, 2.6 s at 301k.
