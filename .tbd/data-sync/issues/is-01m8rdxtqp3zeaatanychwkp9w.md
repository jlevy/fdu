---
type: is
id: is-01m8rdxtqp3zeaatanychwkp9w
title: "PR #238 A5: nothing checks that every workspace member is named fdu or fdu-*, which the guard relies on"
kind: bug
status: closed
priority: 3
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8rdxg6qf4ambgcyt24fcwm1
hold: null
hold_until: null
created_at: 2026-12-01T09:10:45.238Z
updated_at: 2026-12-01T09:55:09.441Z
started_at: 2026-12-01T09:10:51.704Z
closed_at: 2026-12-01T09:55:09.441Z
close_reason: "Review A5 on PR #238 fixed (head a7651ffc, CI run 46619592083 green); disposition https://github.com/jlevy/fdu/pull/238#issuecomment-7307396336"
resolution: null
duplicate_of: null
---
Low suggestion. Makefile guard comment. Review: https://github.com/jlevy/fdu/pull/238#issuecomment-7306209592. Add a cheap check, ideally in an existing test, that every workspace member's package name matches fdu or fdu-*.
