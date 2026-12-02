---
type: is
id: is-01m8tfga0wgd1556gfnzq8as2q
title: "PR #239 C3: assert LEAN matches syntax.language at the top of scan_piece"
kind: task
status: closed
priority: 3
version: 3
delegate: claude-code@spud10
labels: []
dependencies: []
parent_id: is-01m8tfg3fsdhmdpxrx8axeg733
hold: null
hold_until: null
review: null
created_at: 2026-12-02T04:16:48.146Z
updated_at: 2026-12-02T04:59:45.767Z
started_at: 2026-12-02T04:16:59.178Z
closed_at: 2026-12-02T04:59:45.765Z
close_reason: "fixed in d345e3e0 on #239; disposition https://github.com/jlevy/fdu/pull/239#issuecomment-7335427800"
resolution: null
duplicate_of: null
---
Suggestion. content_code_metrics.rs:609. debug_assert_eq!(LEAN, syntax.language == Language::Lean). PR #239, https://github.com/jlevy/fdu/pull/239#issuecomment-7334420351
