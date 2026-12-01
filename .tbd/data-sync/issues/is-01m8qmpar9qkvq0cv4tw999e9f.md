---
type: is
id: is-01m8qmpar9qkvq0cv4tw999e9f
title: "PR #236 A3: remove blanket collapsible_if allow and collapse the 62 if-let sites"
kind: bug
status: closed
priority: 2
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qmp9bbpxg46a1t8j1cr11q
hold: null
hold_until: null
created_at: 2026-12-01T01:49:45.097Z
updated_at: 2026-12-01T03:27:39.281Z
started_at: 2026-12-01T01:49:51.378Z
closed_at: 2026-12-01T03:27:39.281Z
close_reason: "fixed in 527402bc: clippy --fix collapsed every nested if; both collapsible_if allows dropped; make check and cross-lint (5 targets) clean. Dispositions: https://github.com/jlevy/fdu/pull/236#issuecomment-7299717654"
resolution: null
duplicate_of: null
---
Medium. Cargo.toml:24-27, crates/fdu-py/Cargo.toml:49. Covers fdu-hs34. Review: https://github.com/jlevy/fdu/pull/236#issuecomment-7297589523 (PR #236).
