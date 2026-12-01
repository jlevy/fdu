---
type: is
id: is-01m8rdxtqp3zeaatanychwkp9w
title: "PR #238 A5: nothing checks that every workspace member is named fdu or fdu-*, which the guard relies on"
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
created_at: 2026-12-01T09:10:45.238Z
updated_at: 2026-12-01T09:10:51.704Z
started_at: 2026-12-01T09:10:51.704Z
---
Low suggestion. Makefile guard comment. Review: https://github.com/jlevy/fdu/pull/238#issuecomment-7306209592. Add a cheap check, ideally in an existing test, that every workspace member's package name matches fdu or fdu-*.
