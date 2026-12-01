---
type: is
id: is-01m8qew4rds6tq6n11byw1efyx
title: Migrate to notify 9 once it clears the cool-off (2026-12-05)
kind: task
status: in_progress
priority: 2
version: 3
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
updated_at: 2026-12-01T03:04:06.953Z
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

Context from PR #219/#220 review B (2026-12-01):
- #219 B2 residual (documented in watch.rs `WatchPlan`, the engine architecture's Native Observation, and the CHANGELOG): a directory created unreadable where notify registers it, and made readable after the batch naming its create was cut but before the consumer probes it, stays unwatched; and a directory made unreadable inside a new one before notify reads the create. Both are refusals notify 8.2 keeps to itself. notify 9's inotify reports a refused runtime registration with its path (`WalkFailure::Report` in handle_inotify's add_watches loop) and continues the walk; on migration, map that error to `WatchPlan::refused` (today `run_worker` escalates the root for any non-limit error) and drop `Look::Probe` and the `attributes_changed` create check if notify's report covers them.
- #220 B5 (deferred): retry `WatchPlan::failed` entries on more occasions than an event naming them or an escalation covering them (for example after any later registration succeeds). Revisit once notify 9 scopes its watch-limit errors and retries incomplete recursive watches, since that changes which failures enter `failed`.
- The lock moved to notify 8.2.1 in #219 (b82de661), whose inotify `remove_watch` ignores stale descriptors; `WatchPlan::cover` no longer depends on `unwatch` succeeding either way.
