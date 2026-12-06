---
type: is
id: is-01m96b34fxg84qzrsqw92j16hn
title: Require the loaded native extension in installed graph wheel receipts
kind: bug
status: closed
priority: 2
version: 3
spec_path: docs/project/specs/active/plan-2026-11-30-fdu-code-structure-scanners.md
delegate: codex@spud10.local
labels: []
dependencies: []
parent_id: is-01m93nj7aynx7fwbb10yjawjf5
hold: null
hold_until: null
review: null
created_at: 2026-12-06T18:50:35.385Z
updated_at: 2026-12-06T18:51:52.225Z
started_at: 2026-12-06T18:50:37.578Z
closed_at: 2026-12-06T18:51:52.225Z
close_reason: null
resolution: null
duplicate_of: null
---
Review A1 in https://github.com/jlevy/fdu/pull/435#issuecomment-7435061046 required the actual runtime extension and its package in the claimed wheel. Fixed in 352b84c0b93f8301ef14ce2d02342e343cc7aa0b and independently verified by the exact follow-up with 21 tests and 13 negative identity controls.
