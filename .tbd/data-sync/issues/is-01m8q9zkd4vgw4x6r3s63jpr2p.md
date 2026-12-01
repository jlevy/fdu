---
type: is
id: is-01m8q9zkd4vgw4x6r3s63jpr2p
title: "PR #226 A2: Python speed claim unrecorded and mixes a mean with a median"
kind: bug
status: closed
priority: 2
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8q9z31s1kztq1nr5ej1fwvb
hold: null
hold_until: null
created_at: 2026-11-30T22:42:34.532Z
updated_at: 2026-11-30T23:39:29.035Z
started_at: 2026-11-30T22:43:28.953Z
closed_at: 2026-11-30T23:39:29.035Z
close_reason: "Fixed in 8d76bfa4 and the #226 description: no time quoted; recording tracked by fdu-88o1 and fdu-u9mr. Reply https://github.com/jlevy/fdu/pull/226#issuecomment-7295375318"
resolution: null
duplicate_of: null
---
Medium. CHANGELOG.md:49-50 on claude/metabrowser-up-perf-4-python-rows: 720 ms is a mean of medians, 415 ms a median of medians; not recorded. Review: https://github.com/jlevy/fdu/pull/226#issuecomment-7294021299
