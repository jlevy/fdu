---
type: is
id: is-01m8qew4rds6tq6n11byw1efyx
title: Migrate to notify 9 once it clears the cool-off (2026-12-05)
kind: task
status: open
priority: 2
version: 5
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-core-efficiency-and-concurrency.md
delegate: claude-code@vm
labels:
  - watch
  - dependencies
dependencies: []
parent_id: is-01m8pvv98qtse81qex61mre9b8
deferred_until: 2026-12-05T00:00:00.000Z
hold: null
hold_until: null
created_at: 2026-12-01T00:08:04.109Z
updated_at: 2026-12-01T03:04:12.514Z
started_at: 2026-12-01T03:04:06.953Z
---
notify 9.0.0 was published to crates.io on 2026-11-21 (rust-version 1.91) and clears the repository's 14-day cool-off on 2026-12-05; do not take it before then (SUPPLY-CHAIN-SECURITY.md). The toolchain-floor change (branch claude/fdu-toolchain-modern) raised fdu's floor to Rust 1.100 and moved the lock to notify 8.2.2 and notify-types 2.3.1, so the floor no longer blocks 9; only the cool-off does.

notify 9 fixes that matter to fdu's watch layer (crates/fdu-core/src/watch.rs, watch_session.rs):
- inotify `PathNotFound` errors carry the requested path.
- An incomplete recursive watch is retried when `watch()` is called again for it.
- inotify ENOSPC is reported as `ErrorKind::MaxFilesWatch` rather than a generic I/O error.
- kqueue reports recoverable child errors and continues instead of failing the watch.
- Ancestor symlink loops are detected during recursive registration.
- Large recursive registrations no longer overflow the inotify event queue.

Re-evaluate fdu's own watch-around code against what notify 9 now does itself, in particular the fixes in stack #228 (#219, #220): keep what is still needed, delete what notify now handles, and keep fdu's observable behavior (failed-watch marking, coverage reporting, error kinds surfaced to Python and the CLI) pinned by tests. Read notify's docs/UPGRADING_V8_TO_V9.md for API changes (EventKindMask, user_data in EventAttributes, debouncer changes).

Do after 2026-12-05: `cargo update -p notify --precise 9.0.0` plus the Cargo.toml requirement change in crates/fdu-core, re-run `make supply-chain` and `make audit` (check new or changed transitive crates and their ages), adapt the code, `make check`, `make cross-lint`, and let CI's three-OS watch tests (inotify, FSEvents, ReadDirectoryChangesW) and the arm64 job run. Done when fdu builds on notify 9 with watch-around code reduced to what notify 9 still lacks, each remaining workaround citing the notify behavior it covers.

## Notes

2026-12-01, from review C on jlevy/fdu#219 (comment 7299271709), read from notify 9.0.0's source: (1) its recursive walk reports a refused directory and keeps going (walk.rs:15-22, inotify.rs:1166-1179); (2) its unwatch keeps coverage from a recursive watch above (notify-rs/notify#1097). Together these make most of fdu's WatchPlan (watch.rs, added in #219/#220) deletable, and WatchPlan's unwatch step will not work unchanged on notify 9, so migrate and delete rather than port. Also needs Rust >= 1.91: lands after #236 (MSRV = pinned 1.100).
