---
type: is
id: is-01m8qqfpp1mn739rg2zzdacp9s
title: "PR #232 A1: new fdu-py test inherits a flaky count-bounded ready() helper"
kind: bug
status: closed
priority: 2
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qqf5af5z0r4ex0tq32vhnk
hold: null
hold_until: null
created_at: 2026-12-01T02:38:33.665Z
updated_at: 2026-12-01T04:00:39.294Z
started_at: 2026-12-01T02:38:50.139Z
closed_at: 2026-12-01T04:00:39.293Z
close_reason: "Fixed in 9c31a196 (PR #232 A1): ready() bounded by a 30 s deadline; 350 stress runs and 50 pytest runs pass."
resolution: null
duplicate_of: null
---
Medium. fdu-py opened_binding.rs:1413-1422 ready() allows 10,000 yield_now calls; bound by time instead. Review: https://github.com/jlevy/fdu/pull/232 (review A).
