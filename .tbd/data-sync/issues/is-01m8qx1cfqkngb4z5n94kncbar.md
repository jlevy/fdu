---
type: is
id: is-01m8qx1cfqkngb4z5n94kncbar
title: "PR #237 A2: docs say the rust-cache holds no executables; it holds third-party build scripts and proc macros"
kind: bug
status: closed
priority: 2
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qx12kxy39wa3784f82pm0m
hold: null
hold_until: null
created_at: 2026-12-01T04:15:35.927Z
updated_at: 2026-12-01T04:25:05.643Z
started_at: 2026-12-01T04:15:44.797Z
closed_at: 2026-12-01T04:25:05.643Z
close_reason: "fixed in ab5036a0: SUPPLY-CHAIN-SECURITY.md, AGENTS.md and ci.yml comment corrected"
resolution: null
duplicate_of: null
---
Medium. SUPPLY-CHAIN-SECURITY.md:18-19, AGENTS.md:256-257, .github/workflows/ci.yml:34. Reword: safe because only a push to main can write it. PR #237, review https://github.com/jlevy/fdu/pull/237#issuecomment-7300432508
