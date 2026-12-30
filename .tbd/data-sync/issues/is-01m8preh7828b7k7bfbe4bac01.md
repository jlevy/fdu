---
type: is
id: is-01m8preh7828b7k7bfbe4bac01
title: Correctness fixes found integrating the opened root into an embedder (#215 follow-up)
kind: epic
status: closed
priority: 2
version: 10
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-query-semantics-paging-observation.md
delegate: claude-code@vm
labels: []
dependencies: []
child_order_hints:
  - is-01m8prehw4aat7ftqyxbp8mq52
  - is-01m8prejjm7ahbn0g4ggkg8ygv
  - is-01m8prekadmqaja2fqgp7k9afh
  - is-01m8prekzpx0ynf1xx9d3z3mkk
hold: null
hold_until: null
review: null
created_at: 2026-11-30T17:36:09.448Z
updated_at: 2026-12-30T15:48:07.178Z
started_at: 2026-11-30T17:36:16.198Z
closed_at: 2026-12-30T15:48:07.178Z
close_reason: "Shipped in fdu 0.7.0: all four child fixes (fdu-qz8h, fdu-b827, fdu-idcf, fdu-vcr1) merged in PRs #218, #219, and #220."
resolution: null
duplicate_of: null
---
Fixes verified against main 9d6dba3 from an embedder's integration review (jlevy/fdu#215). Each is a general improvement: a registry schema the engine refuses, a watch start error that loses its OS error and names the wrong path, observation that a single unreadable directory refuses for the whole root, and reconciled observation gaps that stay in tree status forever. Shipped as a stack of draft PRs.

## Notes

Stack #221: PRs #218, #219, #220 (draft). Children closed; this epic closes when the stack merges.
