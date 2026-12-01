---
type: is
id: is-01m8qn1vhsavfc5ty57ws5gxf9
title: "PR #223 B10: the memory table's rows do not sum to its totals (Low)"
kind: bug
status: in_progress
priority: 3
version: 2
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qn1684qn1p5wcc0vz11rck
hold: null
hold_until: null
created_at: 2026-12-01T01:56:02.744Z
updated_at: 2026-12-01T01:56:10.566Z
started_at: 2026-12-01T01:56:10.566Z
---
Low. Plan 1:194-204: rows sum to 227.9 MB and 42.9 MB against 220.8 and 41.7; about 757 against 733 B/entry. PR #223, review https://github.com/jlevy/fdu/pull/223#issuecomment-7297545222
