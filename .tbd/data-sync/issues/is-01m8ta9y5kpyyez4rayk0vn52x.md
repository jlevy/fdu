---
type: is
id: is-01m8ta9y5kpyyez4rayk0vn52x
title: "PR #239 B1: code-off claims overstate H201's gate; widen and run fdu-h6c4"
kind: bug
status: in_progress
priority: 1
version: 2
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8ta9xte82a1da4508sekw80
hold: null
hold_until: null
created_at: 2026-12-02T02:45:56.531Z
updated_at: 2026-12-02T02:46:08.949Z
started_at: 2026-12-02T02:46:08.949Z
---
Medium. https://github.com/jlevy/fdu/pull/239#issuecomment-7332910188. exp-233 Decision, docs/project/guides/performance-loop.md:945 (H201), the PR body's Performance section, the review A disposition's What remains, and fdu-h6c4 describe the code-off half of H201's gate as flat and non-inferior. default-tree user CPU is inconclusive (+0.43% [-2.84%, +4.84%]); wall is inconclusive for default-tree and text-prose; review B measured code-off jobs at ~+2% CPU on Linux x86-64 with identical callgrind instruction counts (placement, not Lean work). Fix: restate the claims, widen fdu-h6c4 to default-tree, content-basic, text-prose on cpu_ns and wall, run it with an instruction-count arm.
