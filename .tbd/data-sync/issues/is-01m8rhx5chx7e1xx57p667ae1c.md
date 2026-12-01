---
type: is
id: is-01m8rhx5chx7e1xx57p667ae1c
title: "Address PR #238 review B: sdist and guard-test directories, build-directory guidance, wording"
kind: task
status: closed
priority: 2
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
hold: null
hold_until: null
created_at: 2026-12-01T10:20:17.680Z
updated_at: 2026-12-01T11:04:52.277Z
started_at: 2026-12-01T10:20:20.334Z
closed_at: 2026-12-01T11:04:52.271Z
close_reason: "Fixed B1-B4 of PR #238 review B (https://github.com/jlevy/fdu/pull/238) in 037b8b2c, 45507048, 02a914ae, 38158ccf; head 38158ccf, CI run 46631034037 green; disposition https://github.com/jlevy/fdu/pull/238#issuecomment-7309127908"
resolution: null
duplicate_of: null
---
Review B (https://github.com/jlevy/fdu/pull/238#issuecomment-7307934695), verdict approve, four Low findings at head a7651ffc.
B1 Makefile:560-570: python-sdist-smoke unsets CARGO_TARGET_DIR and CARGO_BUILD_BUILD_DIR, but CARGO_BUILD_TARGET_DIR, build.target-dir, and build.build-dir still redirect the sdist build; set both explicitly under sdist_dir.
B2 scripts/target-owner.test.mjs:18-24, :55-56, :148-150: the default-build-directory case follows a developer's build.build-dir into a real directory; pin it to scratch/target and assert equal.
B3 AGENTS.md:123, :133-137, release-process.md:610, linux-host-gate.md:43, :79, stability_pass.py:988: own target directory guidance should also cover a fixed build directory.
B4 Makefile:46-47 says 'rebuilds its dependency'; AGENTS.md states the sdist default-toolchain fact twice.
