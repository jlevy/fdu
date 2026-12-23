---
type: is
id: is-01maj7en2w32vn4x0kpcafvjt7
title: "Graph export workers use 2 MiB stacks: nested source that v0.8.0 parses aborts the process"
kind: bug
status: closed
priority: 0
version: 3
labels:
  - campaign-3
dependencies:
  - type: blocks
    target: is-01maj4fz26s5fnxt9k64qvjw8a
parent_id: is-01mah6pkjhjrpks61d78xfdtrg
review: null
created_at: 2026-12-23T19:53:33.532Z
updated_at: 2026-12-23T20:51:18.878Z
closed_at: 2026-12-23T20:29:14.678Z
close_reason: "Fixed in 9538a5bf on claude/compassionate-brown-4ncy3k: 8 MiB worker stacks, regression test, outcome parity with v0.8.0 over 108 nested sources"
resolution: null
duplicate_of: null
---
#499 moved JS/TS, Python and Lean parsing from the 8 MiB main thread to scope.spawn workers with Rust's 2 MiB default. Files within the recursion preflight limits (for example Python: 250 nested parentheses with 4 'not' each) abort with SIGABRT; v0.8.0 parses them, and RUST_MIN_STACK=8 MiB restores parity on every probed case. Fix: spawn workers with an explicit 8 MiB stack and add a regression test.
