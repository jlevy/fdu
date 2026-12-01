---
type: is
id: is-01m8rhx5chx7e1xx57p667ae1c
title: "Address PR #238 review B: sdist and guard-test directories, build-directory guidance, wording"
kind: task
status: in_progress
priority: 2
version: 2
delegate: claude-code@vm
labels: []
dependencies: []
hold: null
hold_until: null
created_at: 2026-12-01T10:20:17.680Z
updated_at: 2026-12-01T10:20:20.334Z
started_at: 2026-12-01T10:20:20.334Z
---
Review B (https://github.com/jlevy/fdu/pull/238#issuecomment-7307934695), verdict approve, four Low findings at head a7651ffc.
B1 Makefile:560-570: python-sdist-smoke unsets CARGO_TARGET_DIR and CARGO_BUILD_BUILD_DIR, but CARGO_BUILD_TARGET_DIR, build.target-dir, and build.build-dir still redirect the sdist build; set both explicitly under sdist_dir.
B2 scripts/target-owner.test.mjs:18-24, :55-56, :148-150: the default-build-directory case follows a developer's build.build-dir into a real directory; pin it to scratch/target and assert equal.
B3 AGENTS.md:123, :133-137, release-process.md:610, linux-host-gate.md:43, :79, stability_pass.py:988: own target directory guidance should also cover a fixed build directory.
B4 Makefile:46-47 says 'rebuilds its dependency'; AGENTS.md states the sdist default-toolchain fact twice.
