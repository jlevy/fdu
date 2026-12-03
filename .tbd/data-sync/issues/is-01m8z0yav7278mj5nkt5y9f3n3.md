---
type: is
id: is-01m8z0yav7278mj5nkt5y9f3n3
title: Diagnose intermittent macOS handoff failures on external scratch
kind: bug
status: in_progress
priority: 3
version: 2
delegate: codex@spud10
labels: []
dependencies: []
hold: null
hold_until: null
created_at: 2026-12-03T22:38:31.270Z
updated_at: 2026-12-03T22:43:14.922Z
started_at: 2026-12-03T22:43:14.921Z
---
On the reviewed #277 commit 1edb68662f2979915e89ec15f29208467a497c39, the macOS local handoff passed the all-build-features test suite, CLI goldens, docs and performance evidence checks. The library-only test build hit an incremental-object copy error. Disabling incremental compilation recovered the compile.

The no-default-build-features suite then reported two different five-second timeouts on successive attempts. The first was opened-root discovery in a_control_over_a_bound_is_refused_while_its_listing_commits. That test passed three isolated trials and the subsequent two-thread suite. The later suite failed a_fifo_target_does_not_block_atomic_writeback while a separate snapshot writeback took more than 60 seconds. The all-build-features suite on the same source passed both tests. Another source observation found the low-CPU library test process in an uninterruptible kernel wait.

Reproduce under isolated host conditions and capture the specific filesystem wait and external scratch behavior. Check the unchanged core cases with both build-feature combinations. Retain test deadlines and assertions while establishing whether the delays come from the host or the write path. Remote CI with all 21 jobs passed on the same head. https://github.com/jlevy/fdu/actions/runs/47212209593
