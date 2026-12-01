---
type: is
id: is-01m8qx1bm3q3xcft54hvjjte9k
title: "PR #237 A1: rust-cache shape check skips lines its regex does not recognise"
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
created_at: 2026-12-01T04:15:35.043Z
updated_at: 2026-12-01T04:25:04.531Z
started_at: 2026-12-01T04:15:43.803Z
closed_at: 2026-12-01T04:25:04.530Z
close_reason: "fixed in 7f218cd7: step reader refuses every unreadable line; reviewer's five inputs are negative tests; mutations killed"
resolution: null
duplicate_of: null
---
Medium. scripts/check-supply-chain.mjs:349-354 (validateRustCacheSteps) drops unmatched lines, so quoted keys, spaced keys, block scalars and a no-with step pass. Fix: fail closed on every step line not blank, a comment, or a plain key: value with an allowed key; refuse block scalars, flow mappings, duplicates; add the five bypass inputs as negative tests. PR #237, review https://github.com/jlevy/fdu/pull/237#issuecomment-7300432508
