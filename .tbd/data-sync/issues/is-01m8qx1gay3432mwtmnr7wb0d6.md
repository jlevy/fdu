---
type: is
id: is-01m8qx1gay3432mwtmnr7wb0d6
title: "PR #237 A6: rust-cache shape relies on defaults of a revision the check does not pin"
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
created_at: 2026-12-01T04:15:39.870Z
updated_at: 2026-12-01T04:25:05.238Z
started_at: 2026-12-01T04:15:47.108Z
closed_at: 2026-12-01T04:25:05.238Z
close_reason: "fixed in 7f218cd7: RUST_CACHE_REVISION exported and enforced; test 'a Rust cache step must pin the revision whose defaults were reviewed'"
resolution: null
duplicate_of: null
---
Low. scripts/check-supply-chain.mjs:284-289. Export the reviewed revision and refuse any other. PR #237, review https://github.com/jlevy/fdu/pull/237#issuecomment-7300432508
