---
type: is
id: is-01m8sy5d8w2tzjqj01qra7qehc
title: Flaky macOS benchmark-runner timeout test reads an empty child-PID file
kind: bug
status: open
priority: 3
version: 1
labels: []
dependencies: []
created_at: 2026-12-01T23:13:45.244Z
updated_at: 2026-12-01T23:13:45.244Z
---
CI run 46765766099 (docs-only head 48825b68 on #223) failed Test (macos-latest) in explorations/benchmarks/tests/test_runner.py:344 test_timeout_kills_the_process_group_and_remains_an_invalid_trial: ValueError: invalid literal for int() with base 10: '' reading the child PID file. The fixture gets 0.2 s before the timeout, so on a slow macOS runner the child may not have written its PID yet. Same workflow passed at 359e9474. Fix: wait for the PID file (bounded) before arming the timeout, or treat an empty file as not-yet-started.
