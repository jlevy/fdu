---
type: is
id: is-01m8rdxsqd2tdtkv46g5qnvy0y
title: "PR #238 A3: AGENTS.md 'covered only by a local build' names no build; the floor claim is untrue of python-sdist-smoke"
kind: bug
status: in_progress
priority: 3
version: 2
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8rdxg6qf4ambgcyt24fcwm1
hold: null
hold_until: null
created_at: 2026-12-01T09:10:44.205Z
updated_at: 2026-12-01T09:10:51.012Z
started_at: 2026-12-01T09:10:51.012Z
---
Low. AGENTS.md:226-230 and AGENTS.md:191. Review: https://github.com/jlevy/fdu/pull/238#issuecomment-7306209592. make python-sdist-smoke builds the sdist with rustup's default toolchain, not the pin, since the sdist ships no rust-toolchain.toml. Name it and qualify line 191.
