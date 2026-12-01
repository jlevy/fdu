---
type: is
id: is-01m8qvhn3zsrqwxkf4h27y03rm
title: "PR #236: give sdist-newer-rust a timeout-minutes (coordinator request, PR #237 rule)"
kind: task
status: closed
priority: 3
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qvhhjxkgaa2px475f9ejt1
hold: null
hold_until: null
created_at: 2026-12-01T03:49:31.903Z
updated_at: 2026-12-01T04:51:46.898Z
started_at: 2026-12-01T03:49:37.679Z
closed_at: 2026-12-01T04:51:46.898Z
close_reason: "Done in 3437f4d9: timeout-minutes: 10 on sdist-newer-rust as the coordinator asked. Margin follow-up: fdu-h8k2."
resolution: null
duplicate_of: null
---
Coordinator request during review B: PR #237 gives every CI job timeout-minutes about 3x the slowest leg's p95, rounded up to 5, minimum 10. sdist-newer-rust legs took about 1.5 min in run 46566081999, so 10.
