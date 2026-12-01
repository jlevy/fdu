---
type: is
id: is-01m8qqfrr6evg5v4qwad61qvfs
title: "PR #232 A3: Python ChangeCancel.cancel() holds the GIL while taking journal locks"
kind: bug
status: in_progress
priority: 2
version: 2
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qqf5af5z0r4ex0tq32vhnk
hold: null
hold_until: null
created_at: 2026-12-01T02:38:35.782Z
updated_at: 2026-12-01T02:38:51.544Z
started_at: 2026-12-01T02:38:51.543Z
---
Low. opened_binding.rs:1188; use py.detach. Review: https://github.com/jlevy/fdu/pull/232 (review A).
