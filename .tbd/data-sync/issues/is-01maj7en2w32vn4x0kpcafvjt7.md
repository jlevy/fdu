---
type: is
id: is-01maj7en2w32vn4x0kpcafvjt7
title: "Graph export workers use 2 MiB stacks: nested source that v0.8.0 parses aborts the process"
kind: bug
status: open
priority: 0
version: 1
labels:
  - campaign-3
dependencies: []
parent_id: is-01mah6pkjhjrpks61d78xfdtrg
created_at: 2026-12-23T19:53:33.532Z
updated_at: 2026-12-23T19:53:33.532Z
---
#499 moved JS/TS, Python and Lean parsing from the 8 MiB main thread to scope.spawn workers with Rust's 2 MiB default. Files within the recursion preflight limits (for example Python: 250 nested parentheses with 4 'not' each) abort with SIGABRT; v0.8.0 parses them, and RUST_MIN_STACK=8 MiB restores parity on every probed case. Fix: spawn workers with an explicit 8 MiB stack and add a regression test.
