---
type: is
id: is-01m8qs7hm15r5zec5nc7s62wef
title: "PR #220 C1: macOS set-aside hides fdu-vcr1's symptom on FSEvents"
kind: bug
status: closed
priority: 2
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qs7h58xaq95jgesjkv6rdj
hold: null
hold_until: null
created_at: 2026-12-01T03:09:03.489Z
updated_at: 2026-12-01T04:00:46.640Z
started_at: 2026-12-01T03:09:04.484Z
closed_at: 2026-12-01T04:00:46.639Z
close_reason: "Fixed in 600167d3 (PR #220 C1): bounded wait off inotify plus a platform-independent scripted test. Reply: https://github.com/jlevy/fdu/pull/220#issuecomment-7300270680"
resolution: null
duplicate_of: null
---
Low. crates/fdu-core/src/opened.rs:7617-7629. Fixed in 600167d3. Review: https://github.com/jlevy/fdu/pull/220#issuecomment-7299272155
