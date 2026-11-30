---
type: is
id: is-01m8q5m9wy9q5mes2t4rzzd8bx
title: Make fdu's packaging work on every target a user installs on
kind: epic
status: open
priority: 1
version: 4
spec_path: docs/project/specs/active/plan-2026-08-14-fdu-release-packaging-python-api-polish.md
labels:
  - packaging
dependencies: []
child_order_hints:
  - is-01m8q5mpqv8rrfhygz8eg271pk
  - is-01m8q5ms37tfa8fgw89ggefmgw
  - is-01m8q5mvfecn5z0c4pq1snwvd1
created_at: 2026-11-30T21:26:30.046Z
updated_at: 2026-11-30T21:26:48.045Z
---
Measured 2026-11-30 against fdu 0.6.0: the sdist fails to build on current stable Rust (1.100.1) because the published manifests deny warnings and fdu-core calls the now-deprecated Atomic::fetch_update; musllinux x86_64/aarch64, win_arm64, and free-threaded CPython (3.13t/3.14t) have no wheel, so they fall back to that broken sdist build. Three stacked layers, one concern each: (1) the sdist builds on every stable Rust; (2) musllinux and win_arm64 wheels; (3) free-threaded wheels or a precise plan. Plan A note: none of the 2026-11-30 plans covers packaging; this links to the release-packaging plan, whose target matrix calls Windows arm64 and musllinux stretch artifacts.
