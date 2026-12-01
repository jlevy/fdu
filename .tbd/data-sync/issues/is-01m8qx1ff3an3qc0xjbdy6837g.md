---
type: is
id: is-01m8qx1ff3an3qc0xjbdy6837g
title: "PR #237 A5: release.yml has no cache only by convention"
kind: bug
status: in_progress
priority: 3
version: 2
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qx12kxy39wa3784f82pm0m
hold: null
hold_until: null
created_at: 2026-12-01T04:15:38.978Z
updated_at: 2026-12-01T04:15:46.503Z
started_at: 2026-12-01T04:15:46.503Z
---
Low. scripts/check-supply-chain.mjs:380 skips workflows without a pull_request trigger. Refuse every cache step there, with a test. PR #237, review https://github.com/jlevy/fdu/pull/237#issuecomment-7300432508
