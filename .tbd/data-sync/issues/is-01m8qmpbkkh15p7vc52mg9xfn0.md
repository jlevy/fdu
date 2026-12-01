---
type: is
id: is-01m8qmpbkkh15p7vc52mg9xfn0
title: "PR #236 A5: sdist-newer-rust blanks RUSTFLAGS and would hide a shipped Cargo config"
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
created_at: 2026-12-01T01:49:45.971Z
updated_at: 2026-12-01T03:27:40.141Z
started_at: 2026-12-01T01:49:51.861Z
closed_at: 2026-12-01T03:27:40.140Z
close_reason: "fixed in e1974703: sdist-newer-rust runs env -u RUSTFLAGS make python-sdist-smoke; both legs green in run 46566081999. Dispositions: https://github.com/jlevy/fdu/pull/236#issuecomment-7299717654"
resolution: null
duplicate_of: null
---
Low. .github/workflows/ci.yml:419 (comment :401). Review: https://github.com/jlevy/fdu/pull/236#issuecomment-7297589523 (PR #236).
