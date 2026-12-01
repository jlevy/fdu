---
type: is
id: is-01m8qvhmfvrjh1g93bhacx7evs
title: "PR #236 B4: stated-floor test passes while one of README.md's two mentions goes stale"
kind: bug
status: closed
priority: 3
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qvhhjxkgaa2px475f9ejt1
hold: null
hold_until: null
created_at: 2026-12-01T03:49:31.258Z
updated_at: 2026-12-01T04:51:46.563Z
started_at: 2026-12-01T03:49:37.171Z
closed_at: 2026-12-01T04:51:46.563Z
close_reason: "Fixed in 6a7b6a35: FLOOR_MENTIONS carries a count per file; rewording README.md:626 fails. Disposition: https://github.com/jlevy/fdu/pull/236#issuecomment-7301170850"
resolution: null
duplicate_of: null
---
Low (suggestion). tests/release/test_metadata.py:478, FLOOR_MENTIONS :486-491; README.md:126 and :626. Test needs only one match per file. Fix: assert the expected count per file. Review: https://github.com/jlevy/fdu/pull/236#issuecomment-7300015807
