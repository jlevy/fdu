---
type: is
id: is-01m8qn1sr4r9re76kg8ce19x07
title: "PR #223 B6: under the decided Q2, A3's descent also pays for the demotion count (Medium)"
kind: bug
status: closed
priority: 2
version: 3
delegate: claude-code@vm
labels: []
dependencies: []
parent_id: is-01m8qn1684qn1p5wcc0vz11rck
hold: null
hold_until: null
created_at: 2026-12-01T01:56:00.900Z
updated_at: 2026-12-01T02:13:13.826Z
started_at: 2026-12-01T01:56:10.553Z
closed_at: 2026-12-01T02:13:13.826Z
close_reason: "Fixed in 90afb777 and a3567689 on jlevy/fdu#223 (head a3567689); dispositions: https://github.com/jlevy/fdu/pull/223#issuecomment-7298370067"
resolution: null
duplicate_of: null
---
Medium. Plan 1:389-391 and plan 2:514 say ignored-last ranking is free for A3's descent; #235's ignored_demoted counts every ignored file ahead of the page's last row, which the roll-ups cannot answer without visiting them. Q13's worst case (plan 2:1061-1063) omits it. PR #223, review https://github.com/jlevy/fdu/pull/223#issuecomment-7297545222
