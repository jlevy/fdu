---
type: is
id: is-01m8qqfpp1mn739rg2zzdacp9s
title: "PR #232 A1: new fdu-py test inherits a flaky count-bounded ready() helper"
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
created_at: 2026-12-01T02:38:33.665Z
updated_at: 2026-12-01T02:38:50.140Z
started_at: 2026-12-01T02:38:50.139Z
---
Medium. fdu-py opened_binding.rs:1413-1422 ready() allows 10,000 yield_now calls; bound by time instead. Review: https://github.com/jlevy/fdu/pull/232 (review A).
