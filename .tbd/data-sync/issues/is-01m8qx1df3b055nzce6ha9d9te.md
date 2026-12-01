---
type: is
id: is-01m8qx1df3b055nzce6ha9d9te
title: "PR #237 A3: rust-cache v2.9.3 omits the virtual workspace root Cargo.toml from its key"
kind: bug
status: closed
priority: 3
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qx12kxy39wa3784f82pm0m
hold: null
hold_until: null
created_at: 2026-12-01T04:15:36.931Z
updated_at: 2026-12-01T04:25:06.106Z
started_at: 2026-12-01T04:15:45.328Z
closed_at: 2026-12-01T04:25:06.106Z
close_reason: "fixed in ab5036a0: limitation documented in the ci.yml cache comment; adoption tracked as fdu-iza4"
resolution: null
duplicate_of: null
---
Low. .github/workflows/ci.yml:82-85 and every rust-cache step. Upstream fix c8037a86 is unreleased. Document the limitation beside the cache comment; adopt the next release after cool-off. PR #237, review https://github.com/jlevy/fdu/pull/237#issuecomment-7300432508
