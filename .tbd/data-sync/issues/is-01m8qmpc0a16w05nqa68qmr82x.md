---
type: is
id: is-01m8qmpc0a16w05nqa68qmr82x
title: "PR #236 A6: local warnings policy depends on the contributor's RUSTFLAGS"
kind: bug
status: closed
priority: 3
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qmp9bbpxg46a1t8j1cr11q
hold: null
hold_until: null
created_at: 2026-12-01T01:49:46.378Z
updated_at: 2026-12-01T03:27:40.709Z
started_at: 2026-12-01T01:49:52.094Z
closed_at: 2026-12-01T03:27:40.709Z
close_reason: "fixed in e1974703: warnings-policy preflight before rust-test and lib-only refuses RUSTFLAGS variants lacking -D warnings; documented in AGENTS.md. Dispositions: https://github.com/jlevy/fdu/pull/236#issuecomment-7299717654"
resolution: null
duplicate_of: null
---
Low. .cargo/config.toml:11-14, Makefile:463-464. Review: https://github.com/jlevy/fdu/pull/236#issuecomment-7297589523 (PR #236).
