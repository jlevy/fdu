---
type: is
id: is-01m8r503kcch4v3aqyhbdetd3d
title: make target-owner finds no fingerprints under cargo 1.100's build-dir layout, so a shared target directory reuses another checkout's artifacts
kind: bug
status: closed
priority: 1
version: 4
delegate: claude-code@vm
labels: []
dependencies: []
child_order_hints:
  - is-01m8rdxg6qf4ambgcyt24fcwm1
hold: null
hold_until: null
created_at: 2026-12-01T06:34:42.668Z
updated_at: 2026-12-01T09:10:34.454Z
started_at: 2026-12-01T07:07:43.621Z
closed_at: 2026-12-01T08:32:09.885Z
close_reason: "Fixed in draft PR #238 (https://github.com/jlevy/fdu/pull/238), branch claude/fdu-toolchain-followup, commits 170ec539, e8d3c50c, 1cfb3980. The guard removes the fdu and fdu-* package directories under */build and */*/build, cargo 1.100's unit layout (also beta 1.101.0-beta.2's). Only the current layout is covered: cargo 1.85.0 and 1.97.1 refuse the workspace (fdu-core requires rustc 1.100). scripts/target-owner.test.mjs (make target-owner-check, part of make check; CI test job on Linux and macOS) builds a probe crate with the pinned cargo and fails if the guard leaves it fresh; it fails on main's Makefile. Two-checkout repro: main's guard served the other checkout's fdu-core in 0.02s; the fixed guard made cargo compile it again. make check and CI run 46604129071 green on 1cfb3980."
resolution: null
duplicate_of: null
---
Found while moving stack #228 onto main at 6deb48af (#236, Rust 1.100.0). The Makefile's target-owner recipe removes 'find $target -maxdepth 3 -type d -name .fingerprint' entries named fdu-*. Cargo 1.100 (the pinned toolchain since #236) keeps each unit's fingerprint at target/<profile>/build/<pkg>/<hash>/fingerprint (no dot, one level deeper; cross targets under target/<triple>/<profile>/build/...), and there is no .fingerprint directory anywhere, so the guard prints its note and removes nothing. The -C metadata hash is also path-independent (the same fdu-core/<hash> directory served two worktrees), so after building a newer checkout, make cross-lint in an older worktree finished in 0.04s per target without checking it. Observed on 2026-12-01: make cross-lint in wt for #220 after #235 built: 'note: ... last built from ...' then Finished in 0.04s for all five targets; touching the sources forced the real check. Fix: make target-owner remove the fdu-* units under the new layout (for example target/*/build/fdu*/ and target/*/*/build/fdu*/, or the units' fingerprint dirs), keep the old .fingerprint path for older cargo if needed, and add a check that fails when the guard matches nothing after a build. AGENTS.md's Build and Test section describes the guard.
