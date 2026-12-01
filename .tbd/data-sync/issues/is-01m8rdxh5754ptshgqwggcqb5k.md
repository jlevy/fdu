---
type: is
id: is-01m8rdxh5754ptshgqwggcqb5k
title: "PR #238 A2: real-cargo guard test pins only the host-profile layout and only that the guard removes enough"
kind: bug
status: in_progress
priority: 3
version: 2
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8rdxg6qf4ambgcyt24fcwm1
hold: null
hold_until: null
created_at: 2026-12-01T09:10:35.431Z
updated_at: 2026-12-01T09:10:50.670Z
started_at: 2026-12-01T09:10:50.670Z
---
Low. scripts/target-owner.test.mjs:19-71, Makefile:35-37. Review: https://github.com/jlevy/fdu/pull/238#issuecomment-7306209592. Build the probe also with --target <host triple>; add a path dependency not named fdu*, assert it stays fresh after the guard; confirm dropping the */*/build glob and rm -rf of the whole build directory each fail the test.
