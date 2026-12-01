---
type: is
id: is-01m8rdxgpb37smrbgh0mrwfwwc
title: "PR #238 A1: target-owner guard and its test look in cargo's target_directory, but cargo 1.100 writes units to build_directory"
kind: bug
status: in_progress
priority: 2
version: 2
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8rdxg6qf4ambgcyt24fcwm1
hold: null
hold_until: null
created_at: 2026-12-01T09:10:34.955Z
updated_at: 2026-12-01T09:10:50.260Z
started_at: 2026-12-01T09:10:50.260Z
---
Medium. Makefile:17, Makefile:38-50, scripts/target-owner.test.mjs:60-64. Review: https://github.com/jlevy/fdu/pull/238#issuecomment-7306209592. With CARGO_BUILD_BUILD_DIR apart from CARGO_TARGET_DIR the guard removes nothing; with a per-checkout {workspace-path-hash} build-dir template, make check fails falsely at target-owner-check. Fix: resolve build_directory (fall back to target_directory), keep the stamp and glob there; test uses the probe's own build_directory; add test cases for both configurations; check every consumer of the resolved target directory.
