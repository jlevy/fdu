---
type: is
id: is-01m8qanrjnb7zg52h1c8z0v8sv
title: "PR #223 A5: the evidence rule is not met by the stack PRs, and the deciding workloads come from one host (Medium)"
kind: bug
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qan6bs7g5b5n6xhaghr22m
hold: null
hold_until: null
created_at: 2026-11-30T22:54:40.725Z
updated_at: 2026-11-30T23:21:20.367Z
started_at: 2026-11-30T22:54:45.939Z
closed_at: 2026-11-30T23:21:20.367Z
close_reason: "Fixed in 452aabe: plan 1 states that stack wall times are unrecorded and the PRs claim only test-guarded figures; a Phase 1 item (fdu-u9mr, annotated) registers opened-root ledger jobs defined from fdu's own surfaces before or with A3."
resolution: null
duplicate_of: null
---
Medium. Plan 1 line 524 and lines 122-131 at ed367083. No stack PR recorded a ledger experiment and no ledger job reads an opened root; the navigation bundle and #227's eight-report mix reproduce the old integration's read pattern. Fix: a Phase 1 item, before or with A3, registering opened-root ledger jobs defined from fdu's own surfaces (CLI filtered report and --watch repaint, Python Index.report, an opened root's paged listing, a generic change follower), and hold the stack's claims to them. PR #223, review https://github.com/jlevy/fdu/pull/223#issuecomment-7294021912
