---
type: is
id: is-01m8qvhknbbgr3d77h84v34wnj
title: "PR #236 B3: warnings-policy preflight logic has no committed test"
kind: bug
status: closed
priority: 2
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qvhhjxkgaa2px475f9ejt1
hold: null
hold_until: null
created_at: 2026-12-01T03:49:30.410Z
updated_at: 2026-12-01T04:51:46.218Z
started_at: 2026-12-01T03:49:36.590Z
closed_at: 2026-12-01T04:51:46.218Z
close_reason: "Fixed in 8b3f15f8: scripts/check-warnings-policy.mjs + .test.mjs, in test:supply-chain and every provenance job. Disposition: https://github.com/jlevy/fdu/pull/236#issuecomment-7301170850"
resolution: null
duplicate_of: null
---
Low. Makefile:147-173. Inline shell decision logic with only a manual run as evidence; CI never runs it. Fix: move logic to a tested script, run the test in make check and CI. Review: https://github.com/jlevy/fdu/pull/236#issuecomment-7300015807
